use crate::{Finalizer, Lifecycle, ResourceKey, WatchEvent};
use std::any::Any;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

pub struct Store {
    pub(crate) state: Arc<Mutex<StoreState>>,
}

pub(crate) struct StoredResource {
    pub(crate) key: ResourceKey,
    pub(crate) desired: Option<Box<dyn Any + Send + Sync>>,
    pub(crate) observed: Option<Box<dyn Any + Send + Sync>>,
    pub(crate) revision: crate::Revision,
    pub(crate) lifecycle: Lifecycle,
    pub(crate) owner: Option<ResourceKey>,
    pub(crate) refs: Vec<ResourceKey>,
    pub(crate) finalizer: Option<Finalizer>,
}

pub(crate) struct StoreState {
    pub(crate) resources: HashMap<ResourceKey, StoredResource>,
    pub(crate) watchers: Vec<mpsc::Sender<WatchEvent>>,
}

mod funcs_for_store;
mod impls_for_store;
