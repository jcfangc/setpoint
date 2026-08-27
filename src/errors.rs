use crate::{Lifecycle, ResourceKey, Revision};
use std::fmt;

#[derive(Debug, Eq, PartialEq)]
pub enum StoreError {
    AlreadyExists(ResourceKey),
    NotFound(ResourceKey),
    TypeMismatch(ResourceKey),
    Conflict {
        expected: Revision,
        actual: Revision,
    },
    OwnerNotFound(ResourceKey),
    OwnerNotActive {
        key: ResourceKey,
        lifecycle: Lifecycle,
    },
    AlreadyOwned(ResourceKey),
    OwnershipCycle(ResourceKey),
    InvalidLifecycle {
        key: ResourceKey,
        lifecycle: Lifecycle,
    },
    FinalizationFailed {
        key: ResourceKey,
        reason: String,
    },
    ChildrenStillExist(ResourceKey),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for StoreError {}

#[derive(Debug)]
pub enum ReconcileError {
    Store(StoreError),
    Driver(String),
}

impl fmt::Display for ReconcileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ReconcileError {}

impl From<StoreError> for ReconcileError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}
