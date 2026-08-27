use crate::{Desired, Lifecycle, Observed, ResourceId, ResourceKey};
use std::sync::Arc;

pub type Finalizer = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

pub struct Resource<T> {
    pub(crate) id: ResourceId<T>,
    pub(crate) desired: Option<Desired<T>>,
    pub(crate) observed: Option<Observed<T>>,
    pub(crate) revision: crate::Revision,
    pub(crate) lifecycle: Lifecycle,
    pub(crate) owner: Option<ResourceKey>,
    pub(crate) refs: Vec<ResourceKey>,
    pub(crate) finalizer: Option<Finalizer>,
}

mod impls_for_resource;
