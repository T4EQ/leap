//! Tests for the provisioning API, with a fake backend in place of the actual provisioning.

use crate::provision_utils::{Call, ProvisionServer, Reply};

use googletest::prelude::*;
use leap_api::types::{
    AllOperationsResponse, BlockDevice, DeviceType, LeapConfig, NetworkConfig, Operation,
    OperationResponse, OperationState, OperationStatus, OperationType, ProvisionStatus,
};
use leap_server::provision::{self, BlockDeviceType};
use reqwest::StatusCode;
use rstest::rstest;
use serde_json::json;
use std::path::PathBuf;
use uuid::Uuid;

const NO_BODY: Option<&()> = None;

fn storage_spec(path: &str) -> serde_json::Value {
    json!({ "path": path })
}

fn network_config() -> NetworkConfig {
    serde_json::from_value(json!({
        "Wireless": { "ssid": "School", "password": "secret", "ip_config": "Dhcp" }
    }))
    .unwrap()
}

fn leap_config() -> LeapConfig {
    serde_json::from_value(json!({
        "downloader_config": {
            "concurrent_downloads": 2,
            "update_interval": "1h",
            "retry_params": { "initial_backoff": "1s", "backoff_factor": 2.0, "max_backoff": "1h" }
        },
        "s3_config": {
            "bucket": "s3://bucket",
            "access_key_id": "id",
            "secret_access_key": "key",
            "endpoint_url": null,
            "force_path_style": null,
            "region": "eu-central-2"
        }
    }))
    .unwrap()
}

fn blockdev(name: &str, ty: BlockDeviceType, size: u64) -> provision::BlockDevice {
    provision::BlockDevice {
        name: name.to_owned(),
        removable: true,
        read_only: false,
        ty,
        size,
        mountpoints: vec![],
        subsystems: "block:scsi:usb".to_owned(),
        children: vec![],
    }
}

/// Each endpoint runs its provisioning action with the settings from the request, and
/// reports the operation with the type that matches it.
#[tokio::test]
#[gtest]
#[rstest]
#[case::query_devices(
    "operation/storage/query_devices",
    None,
    OperationType::StorageDevicesQuery,
    Call::ListBlockdevs
)]
#[case::configure_storage(
    "operation/storage/configure",
    Some(storage_spec("/dev/sdb")),
    OperationType::StorageConfiguration,
    Call::ConfigureStorage(PathBuf::from("/dev/sdb"))
)]
#[case::configure_network(
    "operation/network/configure",
    Some(serde_json::to_value(network_config()).unwrap()),
    OperationType::NetworkConfiguration,
    Call::ConfigureNetwork(network_config())
)]
#[case::configure_leap(
    "operation/leap/configure",
    Some(serde_json::to_value(leap_config()).unwrap()),
    OperationType::LeapConfiguration,
    Call::ConfigureLeap(leap_config())
)]
#[case::finish(
    "operation/finish",
    None,
    OperationType::FinishConfiguration,
    Call::Finish
)]
async fn operation_runs_the_requested_action(
    #[case] endpoint: &str,
    #[case] body: Option<serde_json::Value>,
    #[case] op_type: OperationType,
    #[case] expected_call: Call,
) -> googletest::Result<()> {
    let mut server = ProvisionServer::start()?;
    let op_id = Uuid::new_v4();

    let (status, op) = server.submit(endpoint, op_id, body.as_ref()).await?;
    verify_eq!(status, StatusCode::ACCEPTED)?;
    verify_eq!(
        op,
        Some(Operation {
            op_type,
            op_id,
            op_state: OperationState::Recorded,
        })
    )?;

    let call = server.next_call().await?;
    verify_eq!(
        serde_json::to_value(&call.call).or_fail()?,
        serde_json::to_value(&expected_call).or_fail()?
    )?;
    Ok(())
}

/// An operation is in progress and current while the backend runs it, and keeps the result
/// of the action once it completes.
#[tokio::test]
#[gtest]
async fn operation_reports_progress_and_result() -> googletest::Result<()> {
    let mut server = ProvisionServer::start()?;
    let op_id = Uuid::new_v4();

    server
        .submit("operation/storage/query_devices", op_id, NO_BODY)
        .await?;
    let call = server.next_call().await?;

    let (status, op) = server.query(op_id).await?;
    verify_eq!(status, StatusCode::OK)?;
    verify_that!(
        op,
        some(field!(
            Operation.op_state,
            pat!(OperationState::InProgress { .. })
        ))
    )?;
    let current: OperationResponse = server.get("operation/current").await?;
    verify_that!(current.op, some(field!(Operation.op_id, eq(op_id))))?;

    call.reply(Reply::Devices(vec![
        blockdev("/dev/sda", BlockDeviceType::Disk, 64 << 30),
        blockdev("/dev/sda1", BlockDeviceType::Partition, 32 << 30),
    ]));

    let OperationStatus::Succeeded { data } = server.wait_completed(op_id).await? else {
        return fail!("The operation did not succeed");
    };
    let devices: Vec<BlockDevice> = serde_json::from_value(data).or_fail()?;
    verify_eq!(
        devices,
        vec![
            BlockDevice {
                name: "/dev/sda".to_owned(),
                size: 64 << 30,
                device_type: DeviceType::Disk,
            },
            BlockDevice {
                name: "/dev/sda1".to_owned(),
                size: 32 << 30,
                device_type: DeviceType::Partition,
            },
        ]
    )?;

    let (status, op) = server.query(op_id).await?;
    verify_eq!(status, StatusCode::OK)?;
    verify_that!(
        op,
        some(field!(
            Operation.op_state,
            pat!(OperationState::Completed { .. })
        ))
    )?;
    let current: OperationResponse = server.get("operation/current").await?;
    verify_eq!(current.op, None)?;
    Ok(())
}

/// A failed action reports its reason and leaves the provisioning status unchanged, while a
/// successful one moves the status to the next step.
#[tokio::test]
#[gtest]
async fn status_follows_the_result_of_each_operation() -> googletest::Result<()> {
    let mut server = ProvisionServer::start()?;
    let status: ProvisionStatus = server.get("status").await?;
    verify_eq!(status, ProvisionStatus::StorageConfig)?;

    let failed_op = Uuid::new_v4();
    let body = storage_spec("/dev/sda");
    server
        .submit("operation/storage/configure", failed_op, Some(&body))
        .await?;
    server
        .next_call()
        .await?
        .reply(Reply::Fail("Unable to format /dev/sda".to_owned()));
    verify_eq!(
        server.wait_completed(failed_op).await?,
        OperationStatus::Failed {
            reason: "Unable to format /dev/sda".to_owned()
        }
    )?;
    let status: ProvisionStatus = server.get("status").await?;
    verify_eq!(status, ProvisionStatus::StorageConfig)?;

    let succeeded_op = Uuid::new_v4();
    server
        .submit("operation/storage/configure", succeeded_op, Some(&body))
        .await?;
    server.next_call().await?.reply(Reply::Done);
    verify_eq!(
        server.wait_completed(succeeded_op).await?,
        OperationStatus::Succeeded { data: json!(null) }
    )?;
    let status: ProvisionStatus = server.get("status").await?;
    verify_eq!(status, ProvisionStatus::NetworkConfig)?;
    Ok(())
}

/// Submitting an operation again, while it runs or after it completed, returns the existing
/// operation without running its action a second time.
#[tokio::test]
#[gtest]
async fn resubmitted_operation_runs_once() -> googletest::Result<()> {
    let mut server = ProvisionServer::start()?;
    let op_id = Uuid::new_v4();
    let body = network_config();

    server
        .submit("operation/network/configure", op_id, Some(&body))
        .await?;
    let call = server.next_call().await?;

    let (status, op) = server
        .submit("operation/network/configure", op_id, Some(&body))
        .await?;
    verify_eq!(status, StatusCode::ACCEPTED)?;
    verify_that!(
        op,
        some(all!(
            field!(Operation.op_id, eq(op_id)),
            field!(Operation.op_state, pat!(OperationState::InProgress { .. }))
        ))
    )?;

    call.reply(Reply::Done);
    server.wait_completed(op_id).await?;

    let (status, op) = server
        .submit("operation/network/configure", op_id, Some(&body))
        .await?;
    verify_eq!(status, StatusCode::OK)?;
    verify_that!(
        op,
        some(all!(
            field!(Operation.op_id, eq(op_id)),
            field!(Operation.op_state, pat!(OperationState::Completed { .. }))
        ))
    )?;

    // Had a resubmission run the action again, its call would arrive before this one.
    let next_op = Uuid::new_v4();
    server
        .submit("operation/storage/query_devices", next_op, NO_BODY)
        .await?;
    verify_that!(server.next_call().await?.call, pat!(Call::ListBlockdevs))?;

    let all: AllOperationsResponse = server.get("operation/all").await?;
    let mut ids: Vec<Uuid> = all.ops.iter().map(|op| op.op_id).collect();
    ids.sort();
    let mut expected = vec![op_id, next_op];
    expected.sort();
    verify_eq!(ids, expected)?;
    Ok(())
}

/// Reusing an operation ID for another request is rejected and returns the operation that
/// owns the ID.
#[tokio::test]
#[gtest]
#[rstest]
#[case::other_settings("operation/storage/configure", Some(storage_spec("/dev/sdb")))]
#[case::other_action("operation/storage/query_devices", None)]
async fn reused_operation_id_conflicts(
    #[case] endpoint: &str,
    #[case] body: Option<serde_json::Value>,
) -> googletest::Result<()> {
    let mut server = ProvisionServer::start()?;
    let op_id = Uuid::new_v4();
    server
        .submit(
            "operation/storage/configure",
            op_id,
            Some(&storage_spec("/dev/sda")),
        )
        .await?;
    let call = server.next_call().await?;

    let (status, op) = server.submit(endpoint, op_id, body.as_ref()).await?;
    verify_eq!(status, StatusCode::CONFLICT)?;
    verify_that!(
        op,
        some(all!(
            field!(Operation.op_id, eq(op_id)),
            field!(Operation.op_type, eq(OperationType::StorageConfiguration))
        ))
    )?;

    // The conflict holds after the operation completed too.
    call.reply(Reply::Done);
    server.wait_completed(op_id).await?;
    let (status, _) = server.submit(endpoint, op_id, body.as_ref()).await?;
    verify_eq!(status, StatusCode::CONFLICT)?;
    Ok(())
}

/// A new operation is rejected while another one runs, and accepted once it completes.
#[tokio::test]
#[gtest]
async fn only_one_operation_runs_at_a_time() -> googletest::Result<()> {
    let mut server = ProvisionServer::start()?;
    let running_op = Uuid::new_v4();
    server
        .submit(
            "operation/network/configure",
            running_op,
            Some(&network_config()),
        )
        .await?;
    let call = server.next_call().await?;

    let other_op = Uuid::new_v4();
    let (status, op) = server
        .submit("operation/storage/query_devices", other_op, NO_BODY)
        .await?;
    verify_eq!(status, StatusCode::LOCKED)?;
    verify_that!(op, some(field!(Operation.op_id, eq(running_op))))?;
    let (status, op) = server.query(other_op).await?;
    verify_eq!(status, StatusCode::NOT_FOUND)?;
    verify_eq!(op, None)?;

    call.reply(Reply::Done);
    server.wait_completed(running_op).await?;

    let (status, op) = server
        .submit("operation/storage/query_devices", other_op, NO_BODY)
        .await?;
    verify_eq!(status, StatusCode::ACCEPTED)?;
    verify_that!(op, some(field!(Operation.op_id, eq(other_op))))?;
    verify_that!(server.next_call().await?.call, pat!(Call::ListBlockdevs))?;
    Ok(())
}

/// Requests without a valid operation ID or body are rejected without recording anything.
#[tokio::test]
#[gtest]
#[rstest]
#[case::missing_op_id("operation/storage/query_devices", "", None)]
#[case::invalid_op_id("operation/storage/query_devices", "?op_id=42", None)]
#[case::invalid_body(
    "operation/storage/configure",
    "?op_id=5f0b1b4e-8b0a-4d8e-9b57-3c1a2f9d7e61",
    Some(json!({ "device": "/dev/sda" }))
)]
async fn malformed_request_is_rejected(
    #[case] endpoint: &str,
    #[case] query: &str,
    #[case] body: Option<serde_json::Value>,
) -> googletest::Result<()> {
    let server = ProvisionServer::start()?;
    let mut request = reqwest::Client::new().post(format!("{}{query}", server.url(endpoint)));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.or_fail()?;
    verify_eq!(response.status(), StatusCode::BAD_REQUEST)?;

    let all: AllOperationsResponse = server.get("operation/all").await?;
    verify_eq!(all.ops, vec![])?;
    Ok(())
}
