use super::LocalSource;
use crate::{Desired, DesiredRevision, ResourceId, Source};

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
