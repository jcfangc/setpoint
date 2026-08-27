use super::Ref;
use crate::ResourceId;

impl<T> Ref<T> {
    pub fn to(id: &ResourceId<T>) -> Self {
        Self {
            key: id.key(),
            marker: std::marker::PhantomData,
        }
    }

    pub fn key(&self) -> &crate::ResourceKey {
        &self.key
    }
}
