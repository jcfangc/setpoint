use super::Owner;
use crate::ResourceId;

impl<T> Owner<T> {
    pub fn of(id: &ResourceId<T>) -> Self {
        Self {
            key: id.key(),
            marker: std::marker::PhantomData,
        }
    }

    pub fn key(&self) -> &crate::ResourceKey {
        &self.key
    }
}
