use crate::ResourceKey;
use std::marker::PhantomData;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ref<T> {
    pub(crate) key: ResourceKey,
    pub(crate) marker: PhantomData<fn() -> T>,
}

mod impls_for_ref;
