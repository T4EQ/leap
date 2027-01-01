//! Client side of the provisioning operation flow.
//!
//! Every long-running provisioning action is an operation identified by an ID that the
//! browser generates. Because the ID is ours, a request whose response got lost (for
//! instance because the device switched networks) can be sent again without running the
//! action twice, and its progress can be polled until it completes. See
//! `docs/provisioning_flow.md` for the server side of the flow.
//!
//! [`execute`] submits an operation and waits for its result. [`submit`] and [`wait`] do
//! the two halves separately, and [`resume`] waits for an operation that an earlier page
//! load started.

use std::time::Duration;

use gloo_net::http::{Request, Response};
use gloo_timers::future::sleep;
use leap_api::types::{
    Operation, OperationResponse, OperationState, OperationStatus, OperationType,
};
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

/// How often the device is asked about the state of an operation.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Settings that apply to a single operation request.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// How long to keep submitting and polling before giving up. `None` waits until the
    /// operation completes.
    pub timeout: Option<Duration>,
}

/// What the operation is doing, reported while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// The device has not accepted the operation yet.
    Submitting,
    /// The device accepted the operation and is executing it.
    Running,
    /// The device cannot be reached, for instance while it tests another network.
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OperationError {
    #[error("Failed to serialize request: {0}")]
    Serialize(String),
    #[error("The device did not complete the operation within the expected time")]
    Timeout,
    #[error("Another provisioning operation is in progress ({0:?})")]
    Busy(OperationType),
    #[error("The device rejected the request ({status}): {body}")]
    Rejected { status: u16, body: String },
    #[error("The device does not know about this operation. It may have restarted")]
    Unknown,
    #[error("Unexpected response from the device: {0}")]
    InvalidResponse(String),
    #[error("{0}")]
    Failed(String),
}

/// Measures the time elapsed since an operation started, in order to enforce its timeout.
struct Deadline(Option<f64>);

impl Deadline {
    fn new(options: &Options) -> Self {
        Self(options.timeout.map(|t| now_ms() + t.as_secs_f64() * 1000.0))
    }

    fn check(&self) -> Result<(), OperationError> {
        match self.0 {
            Some(deadline) if now_ms() >= deadline => Err(OperationError::Timeout),
            _ => Ok(()),
        }
    }
}

fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now())
        .unwrap_or_default()
}

fn operation_url(endpoint: &str, op_id: Uuid) -> String {
    format!("/provision/operation{endpoint}?op_id={op_id}")
}

async fn read_operation(response: Response) -> Result<Operation, OperationError> {
    response
        .json::<OperationResponse>()
        .await
        .map_err(|e| OperationError::InvalidResponse(e.to_string()))?
        .op
        .ok_or_else(|| OperationError::InvalidResponse("missing operation".to_owned()))
}

/// Submits the operation at `endpoint` (e.g. `/network/configure`), with `body` as its JSON
/// payload, and returns it once the device has accepted it.
///
/// Requests that do not reach the device are sent again with the same operation ID until
/// the timeout in `options` expires.
pub async fn submit<B: Serialize>(
    endpoint: &str,
    body: Option<&B>,
    options: &Options,
    progress: &dyn Fn(Progress),
) -> Result<Operation, OperationError> {
    submit_until(endpoint, body, &Deadline::new(options), progress).await
}

async fn submit_until<B: Serialize>(
    endpoint: &str,
    body: Option<&B>,
    deadline: &Deadline,
    progress: &dyn Fn(Progress),
) -> Result<Operation, OperationError> {
    let url = operation_url(endpoint, Uuid::new_v4());
    progress(Progress::Submitting);
    loop {
        let request = match body {
            Some(body) => Request::post(&url)
                .json(body)
                .map_err(|e| OperationError::Serialize(e.to_string()))?,
            None => Request::post(&url)
                .build()
                .map_err(|e| OperationError::Serialize(e.to_string()))?,
        };

        match request.send().await {
            Ok(response) => {
                return match response.status() {
                    200 | 202 => read_operation(response).await,
                    423 => Err(OperationError::Busy(
                        read_operation(response).await?.op_type,
                    )),
                    status => Err(OperationError::Rejected {
                        status,
                        body: response.text().await.unwrap_or_default(),
                    }),
                };
            }
            Err(e) => {
                log::warn!("POST {url} failed, retrying: {e}");
                progress(Progress::Unreachable);
            }
        }

        deadline.check()?;
        sleep(POLL_INTERVAL).await;
    }
}

/// Polls the operation with ID `op_id` until it completes and returns its result.
pub async fn wait<T: DeserializeOwned>(
    op_id: Uuid,
    options: &Options,
    progress: &dyn Fn(Progress),
) -> Result<T, OperationError> {
    wait_until(op_id, &Deadline::new(options), progress).await
}

async fn wait_until<T: DeserializeOwned>(
    op_id: Uuid,
    deadline: &Deadline,
    progress: &dyn Fn(Progress),
) -> Result<T, OperationError> {
    let url = operation_url("", op_id);
    loop {
        match Request::get(&url).send().await {
            Ok(response) => match response.status() {
                200 => {
                    let op = read_operation(response).await?;
                    if let OperationState::Completed { status, .. } = op.op_state {
                        return match status {
                            OperationStatus::Succeeded { data } => serde_json::from_value(data)
                                .map_err(|e| OperationError::InvalidResponse(e.to_string())),
                            OperationStatus::Failed { reason } => {
                                Err(OperationError::Failed(reason))
                            }
                        };
                    }
                    progress(Progress::Running);
                }
                404 => return Err(OperationError::Unknown),
                status => {
                    return Err(OperationError::Rejected {
                        status,
                        body: response.text().await.unwrap_or_default(),
                    });
                }
            },
            Err(e) => {
                log::warn!("GET {url} failed, retrying: {e}");
                progress(Progress::Unreachable);
            }
        }

        deadline.check()?;
        sleep(POLL_INTERVAL).await;
    }
}

/// Submits the operation at `endpoint` and waits for its result. The timeout in `options`
/// covers both steps.
pub async fn execute<B: Serialize, T: DeserializeOwned>(
    endpoint: &str,
    body: Option<&B>,
    options: &Options,
    progress: &dyn Fn(Progress),
) -> Result<T, OperationError> {
    let deadline = Deadline::new(options);
    let op = submit_until(endpoint, body, &deadline, progress).await?;
    progress(Progress::Running);
    wait_until(op.op_id, &deadline, progress).await
}

/// Waits for the operation the device is currently executing, if it is of type `op_type`.
/// Pages use this after loading to pick up an operation that an earlier page load started.
///
/// Returns `None` when the device is not executing an operation of that type.
pub async fn resume<T: DeserializeOwned>(
    op_type: OperationType,
    options: &Options,
    progress: &dyn Fn(Progress),
) -> Option<Result<T, OperationError>> {
    let response = match Request::get("/provision/operation/current").send().await {
        Ok(r) => r,
        Err(e) => {
            log::error!("Failed to fetch the current operation: {e}");
            return None;
        }
    };
    let op = match response.json::<OperationResponse>().await {
        Ok(OperationResponse { op }) => op?,
        Err(e) => {
            log::error!("Failed to parse the current operation: {e}");
            return None;
        }
    };
    if op.op_type != op_type {
        return None;
    }

    log::info!("Resuming operation {} ({:?})", op.op_id, op.op_type);
    progress(Progress::Running);
    Some(wait(op.op_id, options, progress).await)
}
