//! Utilities to test the provisioning API: a fake [`ProvisionBackend`] that lets the test
//! decide when and how each provisioning operation completes, and a server running on top
//! of it.

use googletest::prelude::*;
use leap_api::types::{
    LeapConfig, NetworkConfig, Operation, OperationResponse, OperationState, OperationStatus,
    ProvisionStatus,
};
use leap_server::{ProvisionBackend, provision::BlockDevice};
use reqwest::StatusCode;
use std::{
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    task::AbortHandle,
};
use uuid::Uuid;

/// How long to wait for the server to do something the test expects.
const TIMEOUT: Duration = Duration::from_secs(10);

/// A provisioning action requested from the backend.
#[derive(Debug, serde::Serialize)]
pub enum Call {
    ListBlockdevs,
    ConfigureStorage(PathBuf),
    ConfigureNetwork(NetworkConfig),
    ConfigureLeap(LeapConfig),
    Finish,
}

/// How the test completes a [`Call`].
#[derive(Debug)]
pub enum Reply {
    Done,
    Devices(Vec<BlockDevice>),
    Fail(String),
}

impl Reply {
    fn into_result(self) -> anyhow::Result<()> {
        match self {
            Reply::Done => Ok(()),
            Reply::Fail(reason) => Err(anyhow::anyhow!(reason)),
            Reply::Devices(_) => panic!("Devices is only a valid reply to ListBlockdevs"),
        }
    }
}

/// A call the backend received. It runs until the test replies to it.
#[derive(Debug)]
pub struct PendingCall {
    pub call: Call,
    reply: oneshot::Sender<Reply>,
}

impl PendingCall {
    pub fn reply(self, reply: Reply) {
        self.reply
            .send(reply)
            .expect("The provisioning task stopped waiting for the reply");
    }
}

/// Forwards each call to the test and advances its provisioning status when a
/// configuration step succeeds, as the real backend does.
struct FakeBackend {
    calls: mpsc::UnboundedSender<PendingCall>,
    status: ProvisionStatus,
}

impl FakeBackend {
    async fn call(&self, call: Call) -> Reply {
        let (reply, rx) = oneshot::channel();
        self.calls
            .send(PendingCall { call, reply })
            .expect("The test stopped receiving calls");
        rx.await.expect("The test dropped a call without replying")
    }

    async fn configure(&mut self, call: Call, next: ProvisionStatus) -> anyhow::Result<()> {
        self.call(call).await.into_result()?;
        self.status = next;
        Ok(())
    }
}

#[async_trait::async_trait]
impl ProvisionBackend for FakeBackend {
    async fn list_blockdevs(&self) -> anyhow::Result<Vec<BlockDevice>> {
        match self.call(Call::ListBlockdevs).await {
            Reply::Devices(devices) => Ok(devices),
            reply => reply.into_result().map(|()| vec![]),
        }
    }

    async fn configure_network(&mut self, network_config: &NetworkConfig) -> anyhow::Result<()> {
        let call = Call::ConfigureNetwork(network_config.clone());
        self.configure(call, ProvisionStatus::LeapConfig).await
    }

    async fn configure_storage(&mut self, device_path: &Path) -> anyhow::Result<()> {
        let call = Call::ConfigureStorage(device_path.to_owned());
        self.configure(call, ProvisionStatus::NetworkConfig).await
    }

    async fn configure_leap(&mut self, leap_config: &LeapConfig) -> anyhow::Result<()> {
        let call = Call::ConfigureLeap(leap_config.clone());
        self.configure(call, ProvisionStatus::Completed).await
    }

    async fn finish(&mut self) -> anyhow::Result<()> {
        self.call(Call::Finish).await.into_result()
    }

    fn status(&self) -> anyhow::Result<ProvisionStatus> {
        Ok(self.status)
    }
}

/// A provisioning server on top of the fake backend, and a client for its API.
pub struct ProvisionServer {
    local_addr: SocketAddr,
    handle: AbortHandle,
    calls: mpsc::UnboundedReceiver<PendingCall>,
    client: reqwest::Client,
}

impl ProvisionServer {
    pub fn start() -> googletest::Result<Self> {
        let listener = TcpListener::bind("localhost:0").or_fail()?;
        let local_addr = listener.local_addr().or_fail()?;
        let (tx, calls) = mpsc::unbounded_channel();
        let backend = FakeBackend {
            calls: tx,
            status: ProvisionStatus::StorageConfig,
        };
        let handle = tokio::spawn(leap_server::run_provisioning_with_backend(
            listener, backend,
        ))
        .abort_handle();

        Ok(Self {
            local_addr,
            handle,
            calls,
            client: reqwest::Client::new(),
        })
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}/provision/{path}", self.local_addr)
    }

    /// Waits for the next call to the backend.
    pub async fn next_call(&mut self) -> googletest::Result<PendingCall> {
        tokio::time::timeout(TIMEOUT, self.calls.recv())
            .await
            .or_fail()?
            .or_fail()
    }

    /// Submits the operation at `endpoint` (e.g. `operation/storage/configure`) with ID `op_id`.
    pub async fn submit(
        &self,
        endpoint: &str,
        op_id: Uuid,
        body: Option<&impl serde::Serialize>,
    ) -> googletest::Result<(StatusCode, Option<Operation>)> {
        let mut request = self
            .client
            .post(format!("{}?op_id={op_id}", self.url(endpoint)));
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().await.or_fail()?;
        let status = response.status();
        let body: OperationResponse = response.json().await.or_fail()?;
        Ok((status, body.op))
    }

    /// Queries the operation with ID `op_id`.
    pub async fn query(&self, op_id: Uuid) -> googletest::Result<(StatusCode, Option<Operation>)> {
        let response = self
            .client
            .get(format!("{}?op_id={op_id}", self.url("operation")))
            .send()
            .await
            .or_fail()?;
        let status = response.status();
        let body: OperationResponse = response.json().await.or_fail()?;
        Ok((status, body.op))
    }

    pub async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> googletest::Result<T> {
        let response = self.client.get(self.url(path)).send().await.or_fail()?;
        verify_eq!(response.status(), StatusCode::OK)?;
        response.json().await.or_fail()
    }

    /// Polls the operation with ID `op_id` until it completes and returns its status.
    pub async fn wait_completed(&self, op_id: Uuid) -> googletest::Result<OperationStatus> {
        let poll = async {
            loop {
                let (_, op) = self.query(op_id).await?;
                if let Some(OperationState::Completed { status, .. }) = op.map(|op| op.op_state) {
                    return Ok(status);
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(TIMEOUT, poll).await.or_fail()?
    }
}

impl Drop for ProvisionServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}
