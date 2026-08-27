use super::{Store, StoreState, StoredResource};
use crate::{
    Desired, Driver, Lifecycle, Observed, Plan, ReconcileError, Reconciler, Resource, ResourceId,
    ResourceKey, Revision, StoreError, WatchEvent, WatchKind,
};
use std::any::Any;
use std::sync::{mpsc, Arc, Mutex};

use super::funcs_for_store::{emit, mark_deleting, validate_owner};

impl Clone for Store {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
        }
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

impl Store {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(StoreState {
                resources: std::collections::HashMap::new(),
                watchers: Vec::new(),
            })),
        }
    }

    pub fn watch(&self) -> mpsc::Receiver<WatchEvent> {
        let (sender, receiver) = mpsc::channel();
        self.state
            .lock()
            .expect("store lock poisoned")
            .watchers
            .push(sender);
        receiver
    }

    pub fn create<T: Clone + Send + Sync + 'static>(
        &self,
        resource: Resource<T>,
    ) -> Result<Revision, StoreError> {
        let mut state = self.state.lock().expect("store lock poisoned");
        let key = resource.id.key();
        if state.resources.contains_key(&key) {
            return Err(StoreError::AlreadyExists(key));
        }
        validate_owner(&state, &key, resource.owner.as_ref())?;
        let revision = Revision(1);
        state.resources.insert(
            key.clone(),
            StoredResource::from_resource(resource, revision),
        );
        emit(
            &mut state,
            WatchEvent {
                key,
                revision,
                kind: WatchKind::Created,
            },
        );
        Ok(revision)
    }

    pub fn read<T: Clone + Send + Sync + 'static>(
        &self,
        id: &ResourceId<T>,
    ) -> Result<Resource<T>, StoreError> {
        let state = self.state.lock().expect("store lock poisoned");
        let key = id.key();
        let stored = state
            .resources
            .get(&key)
            .ok_or_else(|| StoreError::NotFound(key.clone()))?;
        stored.to_resource(id.clone())
    }

    pub fn update_cas<T: Clone + Send + Sync + 'static>(
        &self,
        id: &ResourceId<T>,
        expected: Revision,
        update: impl FnOnce(&mut Resource<T>),
    ) -> Result<Revision, StoreError> {
        let mut state = self.state.lock().expect("store lock poisoned");
        let key = id.key();
        let current = state
            .resources
            .get(&key)
            .ok_or_else(|| StoreError::NotFound(key.clone()))?;
        if current.revision != expected {
            return Err(StoreError::Conflict {
                expected,
                actual: current.revision,
            });
        }
        let mut resource = current.to_resource(id.clone())?;
        update(&mut resource);
        validate_owner(&state, &key, resource.owner.as_ref())?;
        let revision = Revision(expected.0 + 1);
        state.resources.insert(
            key.clone(),
            StoredResource::from_resource(resource, revision),
        );
        emit(
            &mut state,
            WatchEvent {
                key,
                revision,
                kind: WatchKind::Updated,
            },
        );
        Ok(revision)
    }

    pub fn transfer_owner<T, U>(
        &self,
        child: &ResourceId<T>,
        expected: Revision,
        owner: &ResourceId<U>,
    ) -> Result<Revision, StoreError>
    where
        T: Clone + Send + Sync + 'static,
        U: Clone + Send + Sync + 'static,
    {
        let mut state = self.state.lock().expect("store lock poisoned");
        let child_key = child.key();
        let owner_key = owner.key();
        if !state.resources.contains_key(&owner_key) {
            return Err(StoreError::OwnerNotFound(owner_key));
        }
        let child_resource = state
            .resources
            .get(&child_key)
            .ok_or_else(|| StoreError::NotFound(child_key.clone()))?;
        if child_resource.revision != expected {
            return Err(StoreError::Conflict {
                expected,
                actual: child_resource.revision,
            });
        }
        validate_owner(&state, &child_key, Some(&owner_key))?;
        let mut resource = child_resource.to_resource(child.clone())?;
        resource.owner = Some(owner_key);
        let revision = Revision(expected.0 + 1);
        state.resources.insert(
            child_key.clone(),
            StoredResource::from_resource(resource, revision),
        );
        emit(
            &mut state,
            WatchEvent {
                key: child_key,
                revision,
                kind: WatchKind::Updated,
            },
        );
        Ok(revision)
    }

    pub fn request_delete<T: Clone + Send + Sync + 'static>(
        &self,
        id: &ResourceId<T>,
    ) -> Result<(), StoreError> {
        let mut state = self.state.lock().expect("store lock poisoned");
        let key = id.key();
        if !state.resources.contains_key(&key) {
            return Err(StoreError::NotFound(key));
        }
        mark_deleting(&mut state, &key)
    }

    pub fn finalize<T: Clone + Send + Sync + 'static>(
        &self,
        id: &ResourceId<T>,
    ) -> Result<Lifecycle, StoreError> {
        let key = id.key();
        let (lifecycle, revision, finalizer) = {
            let state = self.state.lock().expect("store lock poisoned");
            let resource = state
                .resources
                .get(&key)
                .ok_or_else(|| StoreError::NotFound(key.clone()))?;
            if state.resources.values().any(|child| {
                child.owner.as_ref() == Some(&key) && child.lifecycle != Lifecycle::Deleted
            }) {
                return Err(StoreError::ChildrenStillExist(key));
            }
            (
                resource.lifecycle,
                resource.revision,
                resource.finalizer.clone(),
            )
        };
        if lifecycle == Lifecycle::Deleted {
            return Ok(Lifecycle::Deleted);
        }
        if lifecycle == Lifecycle::Active {
            return Err(StoreError::InvalidLifecycle { key, lifecycle });
        }
        if let Some(finalizer) = finalizer {
            finalizer().map_err(|reason| StoreError::FinalizationFailed {
                key: key.clone(),
                reason,
            })?;
        }
        let mut state = self.state.lock().expect("store lock poisoned");
        let current = state
            .resources
            .get(&key)
            .ok_or_else(|| StoreError::NotFound(key.clone()))?;
        if current.lifecycle == Lifecycle::Deleted {
            return Ok(Lifecycle::Deleted);
        }
        if current.revision != revision {
            return Err(StoreError::Conflict {
                expected: revision,
                actual: current.revision,
            });
        }
        let resource = state
            .resources
            .get_mut(&key)
            .expect("resource checked above");
        resource.lifecycle = Lifecycle::Deleted;
        resource.revision = Revision(resource.revision.0 + 1);
        let revision = resource.revision;
        emit(
            &mut state,
            WatchEvent {
                key,
                revision,
                kind: WatchKind::Deleted,
            },
        );
        Ok(Lifecycle::Deleted)
    }

    pub fn keys(&self) -> Vec<ResourceKey> {
        self.state
            .lock()
            .expect("store lock poisoned")
            .resources
            .keys()
            .cloned()
            .collect()
    }

    pub fn reconcile<T, D>(
        &self,
        id: &ResourceId<T>,
        driver: &mut D,
    ) -> Result<Plan<T>, ReconcileError>
    where
        T: Clone + PartialEq + Send + Sync + 'static,
        D: Driver<T>,
    {
        let snapshot = self.read(id)?;
        let plan = Reconciler::plan(&snapshot);
        if let Plan::Apply { desired } = &plan {
            let observed = driver
                .apply(&desired.0)
                .map_err(|error| ReconcileError::Driver(error.to_string()))?;
            self.update_cas(id, snapshot.revision(), |resource| {
                resource.set_observed(observed)
            })?;
        }
        Ok(plan)
    }
}

impl StoredResource {
    pub(crate) fn from_resource<T: Clone + Send + Sync + 'static>(
        resource: Resource<T>,
        revision: Revision,
    ) -> Self {
        Self {
            key: resource.id.key(),
            desired: resource
                .desired
                .map(|value| Box::new(value.0) as Box<dyn Any + Send + Sync>),
            observed: resource
                .observed
                .map(|value| Box::new(value.0) as Box<dyn Any + Send + Sync>),
            revision,
            lifecycle: resource.lifecycle,
            owner: resource.owner,
            refs: resource.refs,
            finalizer: resource.finalizer,
        }
    }

    pub(crate) fn to_resource<T: Clone + Send + Sync + 'static>(
        &self,
        id: ResourceId<T>,
    ) -> Result<Resource<T>, StoreError> {
        let desired = match self.desired.as_ref() {
            Some(value) => Some(
                value
                    .downcast_ref::<T>()
                    .cloned()
                    .ok_or_else(|| StoreError::TypeMismatch(self.key.clone()))?,
            ),
            None => None,
        };
        let observed = match self.observed.as_ref() {
            Some(value) => Some(
                value
                    .downcast_ref::<T>()
                    .cloned()
                    .ok_or_else(|| StoreError::TypeMismatch(self.key.clone()))?,
            ),
            None => None,
        };
        Ok(Resource {
            id,
            desired: desired.map(Desired),
            observed: observed.map(Observed),
            revision: self.revision,
            lifecycle: self.lifecycle,
            owner: self.owner.clone(),
            refs: self.refs.clone(),
            finalizer: self.finalizer.clone(),
        })
    }
}
