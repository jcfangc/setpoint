//! Setpoint's first implementation slice: a typed in-memory resource runtime.
//!
//! The crate intentionally keeps the execution boundary small.  A [`Store`]
//! owns durable resource state, while [`Driver`] implementations provide the
//! side effects needed to make observed state converge to desired state.

use std::any::{type_name, Any};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;
use std::sync::{mpsc, Arc, Mutex};

/// A stable identity for a typed resource.
pub struct ResourceId<T> {
    name: String,
    marker: PhantomData<fn() -> T>,
}

impl<T> ResourceId<T> {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            marker: PhantomData,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    fn key(&self) -> ResourceKey {
        ResourceKey {
            type_name: type_name::<T>(),
            name: self.name.clone(),
        }
    }
}

impl<T> Clone for ResourceId<T> {
    fn clone(&self) -> Self {
        Self::new(self.name.clone())
    }
}

impl<T> fmt::Debug for ResourceId<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ResourceId").field(&self.name).finish()
    }
}

impl<T> PartialEq for ResourceId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T> Eq for ResourceId<T> {}

/// A type-erased key used for graph relationships and watch events.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ResourceKey {
    pub type_name: &'static str,
    pub name: String,
}

impl fmt::Display for ResourceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.type_name, self.name)
    }
}

/// Optimistic concurrency revision.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Revision(pub u64);

/// Desired state supplied by a user or a source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Desired<T>(pub T);

/// State confirmed by a driver.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Observed<T>(pub T);

/// A lifecycle state persisted independently from the side effect that removes
/// the resource.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lifecycle {
    Active,
    Deleting,
    Deleted,
}

/// A typed lifecycle owner relation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Owner<T> {
    key: ResourceKey,
    marker: PhantomData<fn() -> T>,
}

impl<T> Owner<T> {
    pub fn of(id: &ResourceId<T>) -> Self {
        Self {
            key: id.key(),
            marker: PhantomData,
        }
    }

    pub fn key(&self) -> &ResourceKey {
        &self.key
    }
}

/// A non-lifecycle reference.  Deleting a referrer never deletes its target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ref<T> {
    key: ResourceKey,
    marker: PhantomData<fn() -> T>,
}

impl<T> Ref<T> {
    pub fn to(id: &ResourceId<T>) -> Self {
        Self {
            key: id.key(),
            marker: PhantomData,
        }
    }

    pub fn key(&self) -> &ResourceKey {
        &self.key
    }
}

pub type Finalizer = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// A typed resource record.  The record is cloneable so reconciliation can
/// work from a consistent snapshot and commit through CAS.
pub struct Resource<T> {
    id: ResourceId<T>,
    desired: Option<Desired<T>>,
    observed: Option<Observed<T>>,
    revision: Revision,
    lifecycle: Lifecycle,
    owner: Option<ResourceKey>,
    refs: Vec<ResourceKey>,
    finalizer: Option<Finalizer>,
}

impl<T: Clone> Clone for Resource<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            desired: self.desired.clone(),
            observed: self.observed.clone(),
            revision: self.revision,
            lifecycle: self.lifecycle,
            owner: self.owner.clone(),
            refs: self.refs.clone(),
            finalizer: self.finalizer.clone(),
        }
    }
}

impl<T> Resource<T> {
    pub fn new(id: ResourceId<T>) -> Self {
        Self {
            id,
            desired: None,
            observed: None,
            revision: Revision(0),
            lifecycle: Lifecycle::Active,
            owner: None,
            refs: Vec::new(),
            finalizer: None,
        }
    }

    pub fn id(&self) -> &ResourceId<T> {
        &self.id
    }
    pub fn revision(&self) -> Revision {
        self.revision
    }
    pub fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
    }
    pub fn desired(&self) -> Option<&Desired<T>> {
        self.desired.as_ref()
    }
    pub fn observed(&self) -> Option<&Observed<T>> {
        self.observed.as_ref()
    }
    pub fn owner(&self) -> Option<&ResourceKey> {
        self.owner.as_ref()
    }
    pub fn refs(&self) -> &[ResourceKey] {
        &self.refs
    }

    pub fn with_desired(mut self, desired: T) -> Self {
        self.desired = Some(Desired(desired));
        self
    }

    pub fn with_observed(mut self, observed: T) -> Self {
        self.observed = Some(Observed(observed));
        self
    }

    pub fn set_desired(&mut self, desired: T) {
        self.desired = Some(Desired(desired));
    }

    pub fn set_observed(&mut self, observed: T) {
        self.observed = Some(Observed(observed));
    }

    pub fn owned_by<U>(mut self, owner: Owner<U>) -> Self {
        self.owner = Some(owner.key);
        self
    }

    pub fn referencing<U>(mut self, reference: Ref<U>) -> Self {
        if !self.refs.contains(&reference.key) {
            self.refs.push(reference.key);
        }
        self
    }

    pub fn with_finalizer(mut self, finalizer: Finalizer) -> Self {
        self.finalizer = Some(finalizer);
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WatchKind {
    Created,
    Updated,
    Deleting,
    Deleted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchEvent {
    pub key: ResourceKey,
    pub revision: Revision,
    pub kind: WatchKind,
}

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

struct StoredResource {
    key: ResourceKey,
    desired: Option<Box<dyn Any + Send + Sync>>,
    observed: Option<Box<dyn Any + Send + Sync>>,
    revision: Revision,
    lifecycle: Lifecycle,
    owner: Option<ResourceKey>,
    refs: Vec<ResourceKey>,
    finalizer: Option<Finalizer>,
}

struct StoreState {
    resources: HashMap<ResourceKey, StoredResource>,
    watchers: Vec<mpsc::Sender<WatchEvent>>,
}

/// A thread-safe in-memory resource store.  Its state is deliberately kept
/// behind one lock so owner transfer and lifecycle transitions are atomic.
#[derive(Clone)]
pub struct Store {
    state: Arc<Mutex<StoreState>>,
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
                resources: HashMap::new(),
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

    /// Atomically transfers one child to an existing owner, rejecting cycles.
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

    /// Marks an owner and all of its descendants as deleting.  Finalization is
    /// a separate operation, so a crash can safely resume from this state.
    pub fn request_delete<T: Clone + Send + Sync + 'static>(
        &self,
        id: &ResourceId<T>,
    ) -> Result<(), StoreError> {
        let mut state = self.state.lock().expect("store lock poisoned");
        let key = id.key();
        if !state.resources.contains_key(&key) {
            return Err(StoreError::NotFound(key));
        }
        mark_deleting(&mut state, &key)?;
        Ok(())
    }

    /// Runs one idempotent finalization attempt.  Children must finalize before
    /// their owner, making the ownership graph a safe deletion order.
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
                resource.observed = Some(Observed(observed))
            })?;
        }
        Ok(plan)
    }
}

impl StoredResource {
    fn from_resource<T: Clone + Send + Sync + 'static>(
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

    fn to_resource<T: Clone + Send + Sync + 'static>(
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

fn validate_owner(
    state: &StoreState,
    child: &ResourceKey,
    owner: Option<&ResourceKey>,
) -> Result<(), StoreError> {
    let Some(owner) = owner else { return Ok(()) };
    if !state.resources.contains_key(owner) {
        return Err(StoreError::OwnerNotFound(owner.clone()));
    }
    if owner == child {
        return Err(StoreError::OwnershipCycle(child.clone()));
    }
    let mut cursor = Some(owner.clone());
    let mut visited = HashSet::new();
    while let Some(key) = cursor {
        if !visited.insert(key.clone()) {
            return Err(StoreError::OwnershipCycle(key));
        }
        if &key == child {
            return Err(StoreError::OwnershipCycle(child.clone()));
        }
        cursor = state
            .resources
            .get(&key)
            .and_then(|resource| resource.owner.clone());
    }
    Ok(())
}

fn mark_deleting(state: &mut StoreState, key: &ResourceKey) -> Result<(), StoreError> {
    let children: Vec<_> = state
        .resources
        .values()
        .filter(|resource| resource.owner.as_ref() == Some(key))
        .map(|resource| resource.key.clone())
        .collect();
    let resource = state
        .resources
        .get_mut(key)
        .ok_or_else(|| StoreError::NotFound(key.clone()))?;
    if resource.lifecycle == Lifecycle::Active {
        resource.lifecycle = Lifecycle::Deleting;
        resource.revision = Revision(resource.revision.0 + 1);
        let revision = resource.revision;
        emit(
            state,
            WatchEvent {
                key: key.clone(),
                revision,
                kind: WatchKind::Deleting,
            },
        );
    }
    for child in children {
        mark_deleting(state, &child)?;
    }
    Ok(())
}

fn emit(state: &mut StoreState, event: WatchEvent) {
    state
        .watchers
        .retain(|watcher| watcher.send(event.clone()).is_ok());
}

/// A plan is intentionally data, so it can be inspected, retried, or persisted
/// before a driver performs an external side effect.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Plan<T> {
    Noop,
    Apply { desired: Desired<T> },
}

pub struct Reconciler;

impl Reconciler {
    pub fn plan<T: Clone + PartialEq>(resource: &Resource<T>) -> Plan<T> {
        if resource.lifecycle() != Lifecycle::Active {
            return Plan::Noop;
        }
        match (resource.desired(), resource.observed()) {
            (Some(desired), Some(observed)) if desired.0 == observed.0 => Plan::Noop,
            (Some(desired), _) => Plan::Apply {
                desired: desired.clone(),
            },
            (None, _) => Plan::Noop,
        }
    }
}

pub trait Driver<T> {
    type Error: fmt::Display;
    fn apply(&mut self, desired: &T) -> Result<T, Self::Error>;
}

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

/// A driver useful for proving convergence without a real runtime.
#[derive(Clone, Debug)]
pub struct FakeDriver<T> {
    observed: Option<T>,
    pub apply_count: usize,
    pub failures_remaining: usize,
}

impl<T> Default for FakeDriver<T> {
    fn default() -> Self {
        Self {
            observed: None,
            apply_count: 0,
            failures_remaining: 0,
        }
    }
}

impl<T: Clone> Driver<T> for FakeDriver<T> {
    type Error = String;

    fn apply(&mut self, desired: &T) -> Result<T, Self::Error> {
        if self.failures_remaining > 0 {
            self.failures_remaining -= 1;
            return Err("fake driver failure".into());
        }
        self.apply_count += 1;
        self.observed = Some(desired.clone());
        Ok(desired.clone())
    }
}

/// A typed revision produced by a desired-state source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesiredRevision<T> {
    pub revision: String,
    pub resources: Vec<(ResourceId<T>, Desired<T>)>,
}

pub trait Source<T> {
    fn current(&self) -> DesiredRevision<T>;
}

/// An in-process source for tests and local development.
#[derive(Clone, Debug)]
pub struct LocalSource<T> {
    revision: String,
    resources: Vec<(ResourceId<T>, Desired<T>)>,
}

impl<T> LocalSource<T> {
    pub fn new(revision: impl Into<String>) -> Self {
        Self {
            revision: revision.into(),
            resources: Vec::new(),
        }
    }

    pub fn set_revision(&mut self, revision: impl Into<String>) {
        self.revision = revision.into();
    }

    pub fn upsert(&mut self, id: ResourceId<T>, desired: T) {
        if let Some(existing) = self
            .resources
            .iter_mut()
            .find(|(existing, _)| existing.name() == id.name())
        {
            *existing = (id, Desired(desired));
        } else {
            self.resources.push((id, Desired(desired)));
        }
    }
}

impl<T: Clone> Source<T> for LocalSource<T> {
    fn current(&self) -> DesiredRevision<T> {
        DesiredRevision {
            revision: self.revision.clone(),
            resources: self.resources.clone(),
        }
    }
}

/// A deliberately narrow Git source: callers provide the already checked-out
/// typed snapshot and its commit.  Fetching, parsing arbitrary manifests, and
/// Git hosting integration remain outside the first runtime slice.
#[derive(Clone, Debug)]
pub struct GitSource<T> {
    commit: String,
    snapshot: Vec<(ResourceId<T>, Desired<T>)>,
}

impl<T> GitSource<T> {
    pub fn from_snapshot(
        commit: impl Into<String>,
        snapshot: Vec<(ResourceId<T>, Desired<T>)>,
    ) -> Self {
        Self {
            commit: commit.into(),
            snapshot,
        }
    }
}

impl<T: Clone> Source<T> for GitSource<T> {
    fn current(&self) -> DesiredRevision<T> {
        DesiredRevision {
            revision: self.commit.clone(),
            resources: self.snapshot.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct App {
        replicas: u32,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct Workload {
        name: &'static str,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct Instance {
        ordinal: u32,
    }

    #[test]
    fn typed_store_supports_cas_and_watch() {
        let store = Store::new();
        let events = store.watch();
        let id = ResourceId::<App>::new("api");
        assert_eq!(
            store.create(Resource::new(id.clone()).with_desired(App { replicas: 2 })),
            Ok(Revision(1))
        );
        assert_eq!(events.recv().unwrap().kind, WatchKind::Created);
        assert_eq!(
            store.update_cas(&id, Revision(1), |resource| resource.desired =
                Some(Desired(App { replicas: 3 }))),
            Ok(Revision(2))
        );
        assert!(matches!(
            store.update_cas(&id, Revision(1), |_| {}),
            Err(StoreError::Conflict { .. })
        ));
    }

    #[test]
    fn ownership_requires_existing_single_owner_and_acyclic_graph() {
        let store = Store::new();
        let app = ResourceId::<App>::new("app");
        let workload = ResourceId::<Workload>::new("workload");
        assert!(matches!(
            store.create(Resource::new(workload.clone()).owned_by(Owner::of(&app))),
            Err(StoreError::OwnerNotFound(_))
        ));
        store.create(Resource::new(app.clone())).unwrap();
        store
            .create(Resource::new(workload.clone()).owned_by(Owner::of(&app)))
            .unwrap();
        assert!(matches!(
            store.transfer_owner(&app, Revision(1), &workload),
            Err(StoreError::OwnershipCycle(_))
        ));
        let other = ResourceId::<App>::new("other");
        store.create(Resource::new(other.clone())).unwrap();
        assert_eq!(
            store.transfer_owner(&workload, Revision(1), &other),
            Ok(Revision(2))
        );
    }

    #[test]
    fn deleting_owner_marks_and_finalizes_children_before_owner() {
        let store = Store::new();
        let app = ResourceId::<App>::new("app");
        let workload = ResourceId::<Workload>::new("workload");
        let instance = ResourceId::<Instance>::new("instance");
        store.create(Resource::new(app.clone())).unwrap();
        store
            .create(Resource::new(workload.clone()).owned_by(Owner::of(&app)))
            .unwrap();
        store
            .create(Resource::new(instance.clone()).owned_by(Owner::of(&workload)))
            .unwrap();
        store.request_delete(&app).unwrap();
        assert_eq!(
            store.read(&instance).unwrap().lifecycle(),
            Lifecycle::Deleting
        );
        assert!(matches!(
            store.finalize(&app),
            Err(StoreError::ChildrenStillExist(_))
        ));
        store.finalize(&instance).unwrap();
        store.finalize(&workload).unwrap();
        assert_eq!(store.finalize(&app), Ok(Lifecycle::Deleted));
        assert_eq!(store.finalize(&app), Ok(Lifecycle::Deleted));
    }

    #[test]
    fn failed_finalizer_is_retryable_and_persistent() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_for_finalizer = attempts.clone();
        let finalizer: Finalizer = Arc::new(move || {
            let attempt = attempts_for_finalizer.fetch_add(1, Ordering::SeqCst);
            if attempt == 0 {
                Err("external system unavailable".into())
            } else {
                Ok(())
            }
        });
        let store = Store::new();
        let id = ResourceId::<App>::new("app");
        store
            .create(Resource::new(id.clone()).with_finalizer(finalizer))
            .unwrap();
        store.request_delete(&id).unwrap();
        assert!(matches!(
            store.finalize(&id),
            Err(StoreError::FinalizationFailed { .. })
        ));
        assert_eq!(store.finalize(&id), Ok(Lifecycle::Deleted));
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn finalizer_can_read_store_without_deadlocking() {
        let store = Store::new();
        let id = ResourceId::<App>::new("app");
        let store_for_finalizer = store.clone();
        let id_for_finalizer = id.clone();
        let finalizer: Finalizer = Arc::new(move || {
            assert_eq!(
                store_for_finalizer
                    .read(&id_for_finalizer)
                    .unwrap()
                    .lifecycle(),
                Lifecycle::Deleting
            );
            Ok(())
        });
        store
            .create(Resource::new(id.clone()).with_finalizer(finalizer))
            .unwrap();
        store.request_delete(&id).unwrap();
        assert_eq!(store.finalize(&id), Ok(Lifecycle::Deleted));
    }

    #[test]
    fn ref_does_not_participate_in_gc() {
        let store = Store::new();
        let app = ResourceId::<App>::new("app");
        let workload = ResourceId::<Workload>::new("workload");
        store.create(Resource::new(app.clone())).unwrap();
        store
            .create(Resource::new(workload.clone()).referencing(Ref::to(&app)))
            .unwrap();
        store.request_delete(&workload).unwrap();
        store.finalize(&workload).unwrap();
        assert_eq!(store.read(&app).unwrap().lifecycle(), Lifecycle::Active);
    }

    #[test]
    fn reconcile_is_idempotent_and_convergent() {
        let store = Store::new();
        let id = ResourceId::<App>::new("app");
        store
            .create(Resource::new(id.clone()).with_desired(App { replicas: 3 }))
            .unwrap();
        let mut driver = FakeDriver::default();
        assert_eq!(
            store.reconcile(&id, &mut driver).unwrap(),
            Plan::Apply {
                desired: Desired(App { replicas: 3 })
            }
        );
        assert_eq!(
            store.read(&id).unwrap().observed(),
            Some(&Observed(App { replicas: 3 }))
        );
        assert_eq!(store.reconcile(&id, &mut driver).unwrap(), Plan::Noop);
        assert_eq!(driver.apply_count, 1);
    }

    #[test]
    fn concurrent_cas_updates_allow_only_one_winner() {
        let store = Store::new();
        let id = ResourceId::<App>::new("app");
        store.create(Resource::new(id.clone())).unwrap();
        let first_store = store.clone();
        let first_id = id.clone();
        let second_store = store.clone();
        let second_id = id.clone();
        let first = std::thread::spawn(move || {
            first_store.update_cas(&first_id, Revision(1), |resource| {
                resource.set_desired(App { replicas: 1 });
            })
        });
        let second = std::thread::spawn(move || {
            second_store.update_cas(&second_id, Revision(1), |resource| {
                resource.set_desired(App { replicas: 2 });
            })
        });
        let results = [first.join().unwrap(), second.join().unwrap()];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(store.read(&id).unwrap().revision(), Revision(2));
    }

    #[test]
    fn source_revision_change_and_rollback_are_normal_inputs() {
        let id = ResourceId::<App>::new("app");
        let mut source = LocalSource::new("revision-a");
        source.upsert(id.clone(), App { replicas: 1 });
        assert_eq!(source.current().revision, "revision-a");
        source.set_revision("revision-b");
        source.upsert(id.clone(), App { replicas: 2 });
        assert_eq!(
            source.current().resources[0].1,
            Desired(App { replicas: 2 })
        );
        source.set_revision("revision-a");
        source.upsert(id, App { replicas: 1 });
        assert_eq!(source.current().revision, "revision-a");
        assert_eq!(
            source.current().resources[0].1,
            Desired(App { replicas: 1 })
        );
    }
}
