//! Handlers for the provisioning API endpoints.
//!
//! This module provides endpoints for:
//! - Configuring network settings.
//! - Listing available storage devices.
//! - Formatting storage.
//! - Configuring the LEAP system.
//! - Completing the provisioning process.
//! - Checking the current provisioning status.

mod operation;
mod task;
mod traits;

use std::sync::{Arc, Mutex};

use actix_web::{HttpResponse, Responder, get, post, web};
use leap_api::types::{
    BlockDevice, BlockDeviceSpec, DeviceType, LeapConfig, NetworkConfig, OperationResponse,
    ProvisionStatus,
};
use serde::Deserialize;
use tokio::sync::mpsc;

use operation::{OperationMap, OperationState, RegistrationError};
use task::{ProvisionJob, ProvisionJobParams};

pub use task::provision_task;
pub use traits::ProvisionBackend;

#[derive(Debug)]
pub struct ProvisionSharedState {
    pub operations: OperationMap,
    pub status: ProvisionStatus,
}

impl ProvisionSharedState {
    pub fn new() -> Self {
        Self {
            operations: OperationMap::new(),
            status: ProvisionStatus::default(),
        }
    }
}

/// Shared resources used in provisioning HTTP handlers.
#[derive(Debug)]
pub struct ProvisionApiData {
    shared_state: Arc<Mutex<ProvisionSharedState>>,
    tx: mpsc::Sender<ProvisionJob>,
}

impl ProvisionApiData {
    pub async fn new(
        shared_state: Arc<Mutex<ProvisionSharedState>>,
        tx: mpsc::Sender<ProvisionJob>,
    ) -> anyhow::Result<Self> {
        Ok(Self { shared_state, tx })
    }
}

impl From<crate::provision::BlockDeviceType> for DeviceType {
    fn from(value: crate::provision::BlockDeviceType) -> Self {
        match value {
            crate::provision::BlockDeviceType::Disk => Self::Disk,
            crate::provision::BlockDeviceType::Partition => Self::Partition,
        }
    }
}

impl From<crate::provision::BlockDevice> for BlockDevice {
    fn from(value: crate::provision::BlockDevice) -> Self {
        Self {
            name: value.name,
            size: value.size,
            device_type: value.ty.into(),
        }
    }
}

async fn submit_operation(
    op_id: uuid::Uuid,
    job_params: ProvisionJobParams,
    provision_data: web::Data<ProvisionApiData>,
) -> HttpResponse {
    let Ok(serialized_params) = job_params.serialized_params() else {
        return HttpResponse::BadRequest().finish();
    };

    let op: leap_api::types::Operation = {
        let mut shared_state = provision_data.shared_state.lock().unwrap();
        match shared_state.operations.register_op(
            op_id,
            job_params.operation_type(),
            serialized_params,
        ) {
            Ok(op) => op.into(),
            Err(RegistrationError::AlreadyRegistered(op)) => {
                return if matches!(op.get_state(), OperationState::Completed { .. }) {
                    HttpResponse::Ok().json(OperationResponse {
                        op: Some(op.into()),
                    })
                } else {
                    HttpResponse::Accepted().json(OperationResponse {
                        op: Some(op.into()),
                    })
                };
            }
            Err(RegistrationError::ConflictingOperation(op)) => {
                return HttpResponse::Conflict().json(OperationResponse {
                    op: Some(op.into()),
                });
            }
            Err(RegistrationError::ReachedMaxInFlight(op)) => {
                return HttpResponse::Locked().json(OperationResponse {
                    op: Some(op.into()),
                });
            }
        }
    };

    provision_data
        .tx
        .send(ProvisionJob {
            op_id,
            params: job_params,
        })
        .await
        .expect(
            "Space in this queue is guaranteed by the number of inflight operations checked above",
        );

    HttpResponse::Accepted().json(OperationResponse { op: Some(op) })
}

#[derive(Clone, Deserialize)]
struct OperationId {
    op_id: uuid::Uuid,
}

/// Configures the network settings.
#[tracing::instrument(skip_all, fields(op_id = %op_id))]
#[post("operation/network/configure")]
async fn set_network_config(
    api_data: web::Data<ProvisionApiData>,
    web::Query(OperationId { op_id }): web::Query<OperationId>,
    web::Json(network_config): web::Json<NetworkConfig>,
) -> impl Responder {
    submit_operation(
        op_id,
        ProvisionJobParams::ConfigureNetwork { network_config },
        api_data,
    )
    .await
}

/// Lists the available block devices.
#[tracing::instrument(skip_all, fields(op_id = %op_id))]
#[post("operation/storage/query_devices")]
async fn get_storage_devs(
    api_data: web::Data<ProvisionApiData>,
    web::Query(OperationId { op_id }): web::Query<OperationId>,
) -> impl Responder {
    submit_operation(
        op_id,
        ProvisionJobParams::GetStorageDevices,
        api_data.clone(),
    )
    .await
}

/// Formats a specific storage device.
#[tracing::instrument(skip_all, fields(op_id = %op_id))]
#[post("operation/storage/configure")]
async fn format_storage(
    api_data: web::Data<ProvisionApiData>,
    web::Query(OperationId { op_id }): web::Query<OperationId>,
    web::Json(BlockDeviceSpec { path }): web::Json<BlockDeviceSpec>,
) -> impl Responder {
    submit_operation(
        op_id,
        ProvisionJobParams::ConfigureStorage { device_path: path },
        api_data,
    )
    .await
}

/// Configures the LEAP system.
#[tracing::instrument(skip_all, fields(op_id = %op_id))]
#[post("operation/leap/configure")]
async fn set_configuration(
    api_data: web::Data<ProvisionApiData>,
    web::Query(OperationId { op_id }): web::Query<OperationId>,
    web::Json(leap_config): web::Json<LeapConfig>,
) -> impl Responder {
    submit_operation(
        op_id,
        ProvisionJobParams::ConfigureLeap { leap_config },
        api_data,
    )
    .await
}

/// Completes the provisioning process.
#[tracing::instrument(skip_all, fields(op_id = %op_id))]
#[post("operation/finish")]
async fn complete_provisioning(
    api_data: web::Data<ProvisionApiData>,
    web::Query(OperationId { op_id }): web::Query<OperationId>,
) -> impl Responder {
    submit_operation(op_id, ProvisionJobParams::Finish, api_data).await
}

/// Returns the requested operation, if it exists.
#[tracing::instrument(skip_all, fields(op_id = %op_id))]
#[get("operation")]
async fn query_operation(
    api_data: web::Data<ProvisionApiData>,
    web::Query(OperationId { op_id }): web::Query<OperationId>,
) -> impl Responder {
    let shared_state = api_data.shared_state.lock().unwrap();
    let op = shared_state.operations.query_op(op_id).map(|op| op.into());
    let found = op.is_some();

    let response = leap_api::provision::operation::get::Response { op };
    if found {
        HttpResponse::Ok().json(response)
    } else {
        HttpResponse::NotFound().json(response)
    }
}

/// Returns all provisioning operations
#[get("operation/current")]
async fn current_operation(api_data: web::Data<ProvisionApiData>) -> impl Responder {
    let shared_state = api_data.shared_state.lock().unwrap();
    let op = shared_state.operations.current_op().map(|op| op.into());

    let response = leap_api::provision::operation::current::get::Response { op };
    HttpResponse::Ok().json(response)
}

/// Returns all provisioning operations
#[get("operation/all")]
async fn all_operations(api_data: web::Data<ProvisionApiData>) -> impl Responder {
    let shared_state = api_data.shared_state.lock().unwrap();
    let ops = shared_state
        .operations
        .all_ops()
        .map(|op| op.into())
        .collect();

    let response = leap_api::provision::operation::all::get::Response { ops };
    HttpResponse::Ok().json(response)
}

/// Returns the current provisioning status, rebooting the system. This request is not expected to
/// return in the happy path.
#[tracing::instrument(skip_all)]
#[get("status")]
async fn status(api_data: web::Data<ProvisionApiData>) -> impl Responder {
    let status = api_data.shared_state.lock().unwrap().status;
    HttpResponse::Ok().json(status)
}
