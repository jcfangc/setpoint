use crate::{Desired, ResourceId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesiredRevision<T> {
    pub revision: String,
    pub resources: Vec<(ResourceId<T>, Desired<T>)>,
}
