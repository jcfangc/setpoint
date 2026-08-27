use crate::{Desired, ResourceId};

#[derive(Clone, Debug)]
pub struct GitSource<T> {
    commit: String,
    snapshot: Vec<(ResourceId<T>, Desired<T>)>,
}

mod impls_for_git_source;
