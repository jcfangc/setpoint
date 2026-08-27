#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WatchKind {
    Created,
    Updated,
    Deleting,
    Deleted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchEvent {
    pub key: crate::ResourceKey,
    pub revision: crate::Revision,
    pub kind: WatchKind,
}
