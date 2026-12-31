//! Defines types and helpers to implement the provisioning operation flow.
//!
//! An operation is defined as any long-running provisioning operation that is
//! undertaken by the server when requested by a client.
//!
//! The operation flow is designed to guarantee that the client can always:
//! - Tell whether a long-running operation has been accepted or not.
//! - Check/poll the completion status of any long-running operation after
//!   submission.
//!
//! On the server:
//! - It can detect submission of already started operations, rejecting
//!   them as already-started. This is particularly useful so that the client
//!   does not trigger the same operation twice, when it has already been
//!   started.
//! - It tracks a list of operations and their states over time, for the duration
//!   of the provisioning flow.

use std::collections::{HashMap, hash_map::Entry};

use jiff::Timestamp;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum OperationType {
    /// The goal of the operation is to configure the storage of the LEAP node.
    StorageConfiguration,
    /// The goal of the operation is to obtain viable storage devices for the LEAP node.
    StorageDevicesQuery,
    /// The goal of the operation is to configure the network of the LEAP node.
    NetworkConfiguration,
    /// The goal of the operation is to configure LEAP-native parameters of the LEAP node.
    LeapConfiguration,
    /// The goal of the operation is to reboot the LEAP node to finish provisioning
    FinishConfiguration,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum OperationStatus {
    /// The operation completed successfully.
    Succeeded {
        /// The result of the operation. It's type depends on the type of
        /// operation that was triggered
        data: serde_json::Value,
    },
    /// The operation failed to run to completion.
    Failed {
        /// The reason for the failure of the operation. Must be human-readable so
        /// it can be shown to the user.
        reason: String,
    },
}

impl From<Result<serde_json::Value, anyhow::Error>> for OperationStatus {
    fn from(value: Result<serde_json::Value, anyhow::Error>) -> Self {
        match value {
            Ok(data) => Self::Succeeded { data },
            Err(err) => Self::Failed {
                reason: err.to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum OperationState {
    /// The operation has been created and recorded, but is not yet started.
    Recorded,
    /// The operation is currently executing.
    InProgress { start_time: Timestamp },
    /// The operation has completed.
    Completed {
        start_time: Timestamp,
        end_time: Timestamp,
        status: OperationStatus,
    },
}

const RECORDED_STATE_STR: &str = "Recorded";
const IN_PROGRESS_STATE_STR: &str = "InProgress";
const COMPLETED_STATE_STR: &str = "Completed";

impl OperationState {
    fn as_str(&'_ self) -> &'static str {
        match self {
            Self::Recorded => RECORDED_STATE_STR,
            Self::InProgress { .. } => IN_PROGRESS_STATE_STR,
            Self::Completed { .. } => COMPLETED_STATE_STR,
        }
    }
}

/// A single operation, with its associated ID and type
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Operation {
    op_type: OperationType,
    op_id: Uuid,
    op_state: OperationState,
}

impl Operation {
    pub fn new_recorded(op_id: Uuid, op_type: OperationType) -> Self {
        Self {
            op_type,
            op_id,
            op_state: OperationState::Recorded,
        }
    }

    pub fn get_state(&self) -> OperationState {
        self.op_state.clone()
    }

    pub fn get_status(&self) -> Option<OperationStatus> {
        if let OperationState::Completed { status, .. } = &self.op_state {
            Some(status.clone())
        } else {
            None
        }
    }
}

#[derive(thiserror::Error, Debug, Clone, Copy)]
pub enum RegistrationError<'a> {
    #[error("The given operation ID matches an operation with different settings")]
    ConflictingOperation(&'a Operation),
    #[error("The operation is already registered")]
    AlreadyRegistered(&'a Operation),
    #[error("Another operation is already ongoing")]
    ReachedMaxInFlight(&'a Operation),
}

#[derive(thiserror::Error, Debug, Clone, Copy)]
pub enum UpdateError {
    #[error("Expected operation with ID {id} to be in state {expected}, but got {actual}")]
    UnexpectedState {
        id: Uuid,
        expected: &'static str,
        actual: &'static str,
    },
    #[error("UnknownOperation with ID: {id}")]
    UnknownOperation { id: Uuid },
}

/// All known operations of the provisioning process.
pub struct OperationMap {
    operations: HashMap<Uuid, (Operation, serde_json::Value)>,
    in_flight_operation: Option<Uuid>,
}

impl std::fmt::Debug for OperationMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Parameters are not printed to avoid disclosing secrets with the debug implementation.
        f.debug_map()
            .entries(self.operations.iter().map(|(k, (op, _))| (k, op)))
            .finish()
    }
}

impl OperationMap {
    pub fn new() -> Self {
        Self {
            operations: HashMap::new(),
            in_flight_operation: None,
        }
    }

    pub fn register_op(
        &mut self,
        op_id: Uuid,
        op_type: OperationType,
        params: serde_json::Value,
    ) -> Result<&Operation, RegistrationError<'_>> {
        if let Some(in_flight_op_id) = self.in_flight_operation
            && !self.operations.contains_key(&op_id)
        {
            return Err(RegistrationError::ReachedMaxInFlight(
                self.operations
                    .get(&in_flight_op_id)
                    .map(|(op, _)| op)
                    .expect("The in_flight_operation should exist in the map"),
            ));
        }

        match self.operations.entry(op_id) {
            Entry::Occupied(entry) => {
                let (existing_op, existing_params) = entry.into_mut();
                let error = if params != *existing_params || existing_op.op_type != op_type {
                    RegistrationError::ConflictingOperation(existing_op)
                } else {
                    RegistrationError::AlreadyRegistered(existing_op)
                };
                Err(error)
            }
            Entry::Vacant(entry) => {
                let (op, _) = entry.insert((Operation::new_recorded(op_id, op_type), params));
                self.in_flight_operation.replace(op_id);
                Ok(op)
            }
        }
    }

    pub fn mark_in_progress(&mut self, op_id: Uuid) -> Result<(), UpdateError> {
        let Some(op) = self.operations.get_mut(&op_id).map(|(op, _)| op) else {
            return Err(UpdateError::UnknownOperation { id: op_id });
        };

        if op.op_state != OperationState::Recorded {
            return Err(UpdateError::UnexpectedState {
                id: op_id,
                expected: RECORDED_STATE_STR,
                actual: op.op_state.as_str(),
            });
        }

        op.op_state = OperationState::InProgress {
            start_time: Timestamp::now(),
        };
        Ok(())
    }

    pub fn mark_completed(
        &mut self,
        op_id: Uuid,
        status: OperationStatus,
    ) -> Result<(), UpdateError> {
        let Some(op) = self.operations.get_mut(&op_id).map(|(op, _)| op) else {
            return Err(UpdateError::UnknownOperation { id: op_id });
        };

        let start_time = match op.op_state {
            OperationState::InProgress { start_time } => start_time,
            _ => {
                return Err(UpdateError::UnexpectedState {
                    id: op_id,
                    expected: IN_PROGRESS_STATE_STR,
                    actual: op.op_state.as_str(),
                });
            }
        };

        let in_flight_op_id = self.in_flight_operation.take();
        assert_eq!(in_flight_op_id, Some(op_id));

        op.op_state = OperationState::Completed {
            start_time,
            end_time: Timestamp::now(),
            status,
        };
        Ok(())
    }

    pub fn query_op(&self, op_id: Uuid) -> Option<&Operation> {
        self.operations.get(&op_id).map(|(op, _)| op)
    }

    pub fn all_ops(&self) -> impl Iterator<Item = &Operation> {
        self.operations.iter().map(|(_, (op, _))| op)
    }

    pub fn current_op(&self) -> Option<&Operation> {
        self.in_flight_operation
            .as_ref()
            .and_then(|op| self.operations.get(op).map(|(op, _)| op))
    }
}

impl From<Operation> for leap_api::types::Operation {
    fn from(value: Operation) -> Self {
        Self {
            op_id: value.op_id,
            op_state: value.op_state.into(),
            op_type: value.op_type.into(),
        }
    }
}

impl From<&Operation> for leap_api::types::Operation {
    fn from(value: &Operation) -> Self {
        value.clone().into()
    }
}

impl From<OperationState> for leap_api::types::OperationState {
    fn from(value: OperationState) -> Self {
        match value {
            OperationState::Recorded => Self::Recorded,
            OperationState::InProgress { start_time } => Self::InProgress { start_time },
            OperationState::Completed {
                start_time,
                end_time,
                status,
            } => Self::Completed {
                start_time,
                end_time,
                status: status.into(),
            },
        }
    }
}

impl From<OperationStatus> for leap_api::types::OperationStatus {
    fn from(value: OperationStatus) -> Self {
        match value {
            OperationStatus::Succeeded { data } => Self::Succeeded { data },
            OperationStatus::Failed { reason } => Self::Failed { reason },
        }
    }
}

impl From<OperationType> for leap_api::types::OperationType {
    fn from(value: OperationType) -> Self {
        match value {
            OperationType::StorageConfiguration => Self::StorageConfiguration,
            OperationType::StorageDevicesQuery => Self::StorageDevicesQuery,
            OperationType::NetworkConfiguration => Self::NetworkConfiguration,
            OperationType::LeapConfiguration => Self::LeapConfiguration,
            OperationType::FinishConfiguration => Self::FinishConfiguration,
        }
    }
}
