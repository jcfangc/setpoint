use crate::ResourceKey;
use std::marker::PhantomData;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Owner<T> {
    pub(crate) key: ResourceKey,
    pub(crate) marker: PhantomData<fn() -> T>,
}

mod impls_for_owner;
