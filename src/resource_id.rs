use std::marker::PhantomData;

pub struct ResourceId<T> {
    pub(crate) name: String,
    pub(crate) marker: PhantomData<fn() -> T>,
}

mod impls_for_resource_id;
