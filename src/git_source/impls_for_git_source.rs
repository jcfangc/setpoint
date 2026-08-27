use super::GitSource;
use crate::{Desired, DesiredRevision, ResourceId, Source};

impl<T> GitSource<T> {
    pub fn from_snapshot(
        commit: impl Into<String>,
        snapshot: Vec<(ResourceId<T>, Desired<T>)>,
    ) -> Self {
        Self {
            commit: commit.into(),
            snapshot,
        }
    }
}

impl<T: Clone> Source<T> for GitSource<T> {
    fn current(&self) -> DesiredRevision<T> {
        DesiredRevision {
            revision: self.commit.clone(),
            resources: self.snapshot.clone(),
        }
    }
}
