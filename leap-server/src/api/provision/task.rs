//! Implementation of a provisioning task loop. The tasks updates the operations
//! map with the results of a job, which serves as an in-memory database for the
//! provisioning history.
//!
//! Results of each provisioning operation are saved in the operation itself, so
//! they can be retreived in the future, serving as a full operation log for the
//! provisioning process.
//!
//! The tasks receives provisioning jobs through an MPSC channel, and processes
//! them in order.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use leap_api::types::LeapConfig;
use leap_api::types::NetworkConfig;

use serde_json::json;
use tokio::sync::mpsc;
use tracing::Instrument;

use super::traits::ProvisionBackend;
use super::{ProvisionSharedState, operation::OperationStatus, operation::OperationType};

// TODO: Add construction for jobs

#[derive(Debug, Clone)]
pub enum ProvisionJobParams {
    GetStorageDevices,
    ConfigureStorage { device_path: PathBuf },
    ConfigureNetwork { network_config: NetworkConfig },
    ConfigureLeap { leap_config: LeapConfig },
    Finish,
}

impl ProvisionJobParams {
    pub fn serialized_params(&self) -> Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::GetStorageDevices => Ok(json!(null)),
            Self::ConfigureStorage { device_path } => serde_json::to_value(device_path),
            Self::ConfigureNetwork { network_config } => serde_json::to_value(network_config),
            Self::ConfigureLeap { leap_config } => serde_json::to_value(leap_config),
            Self::Finish => Ok(json!(null)),
        }
    }

    pub fn operation_type(&self) -> OperationType {
        match self {
            Self::GetStorageDevices { .. } => OperationType::StorageDevicesQuery,
            Self::ConfigureStorage { .. } => OperationType::StorageConfiguration,
            Self::ConfigureNetwork { .. } => OperationType::NetworkConfiguration,
            Self::ConfigureLeap { .. } => OperationType::LeapConfiguration,
            Self::Finish => OperationType::FinishConfiguration,
        }
    }
}

#[derive(Debug)]
pub struct ProvisionJob {
    pub op_id: uuid::Uuid,
    pub params: ProvisionJobParams,
}

/// Executes the provisioning process as indicated by the queued tasks.
pub async fn provision_task(
    mut provision: impl ProvisionBackend,
    shared_state: Arc<Mutex<ProvisionSharedState>>,
    mut rx: mpsc::Receiver<ProvisionJob>,
) {
    fn to_json(val: impl serde::Serialize) -> anyhow::Result<serde_json::Value> {
        Ok(serde_json::to_value(val)?)
    }

    while let Some(job) = rx.recv().await {
        let span = tracing::info_span!("Execute Provision Job", ?job);
        let job = async {
            {
                let mut shared_state = shared_state.lock().unwrap();
                if let Err(err) = shared_state.operations.mark_in_progress(job.op_id) {
                    tracing::error!(error = %err, "Unable to mark operation as InProgress");
                    return;
                }
            }

            let result = match job.params {
                ProvisionJobParams::GetStorageDevices => provision
                    .list_blockdevs()
                    .await
                    .map(|v| {
                        v.into_iter()
                            .map(|b| -> leap_api::types::BlockDevice { b.into() })
                            .collect::<Vec<_>>()
                    })
                    .and_then(to_json),
                ProvisionJobParams::ConfigureStorage { device_path } => provision
                    .configure_storage(&device_path)
                    .await
                    .and_then(to_json),
                ProvisionJobParams::ConfigureNetwork { network_config } => provision
                    .configure_network(&network_config)
                    .await
                    .and_then(to_json),
                ProvisionJobParams::ConfigureLeap { leap_config } => provision
                    .configure_leap(&leap_config)
                    .await
                    .and_then(to_json),
                ProvisionJobParams::Finish => {
                    // Give some time for the finish reply to get out.
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    provision.finish().await.and_then(to_json)
                }
            };

            let op_status: OperationStatus = result.into();
            let provision_status = provision.status().expect(
                "Unable to get provision status. This is a BUG, it should not happen by design",
            );

            {
                let mut shared_state = shared_state.lock().unwrap();
                shared_state.status = provision_status;
                if let Err(err) = shared_state
                    .operations
                    .mark_completed(job.op_id, op_status.clone())
                {
                    tracing::error!(error = %err, op_status = ?op_status, "Unable to mark operation as Completed");
                    // FIXME: Figure out how to mark the provision service health. This should get bubbled
                    // up to the user to let them know they should restart and reboot.
                }
            }
        };

        job.instrument(span).await
    }
}
