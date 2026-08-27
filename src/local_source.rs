use crate::{Desired, ResourceId};

#[derive(Clone, Debug)]
pub struct LocalSource<T> {
    revision: String,
    resources: Vec<(ResourceId<T>, Desired<T>)>,
}

mod impls_for_local_source;
