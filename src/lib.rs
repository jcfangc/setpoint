mod desired;
mod desired_revision;
mod driver;
mod errors;
mod fake_driver;
mod git_source;
mod lifecycle;
mod local_source;
mod observed;
mod owner;
mod plan;
mod ref_;
mod resource;
mod resource_id;
mod resource_key;
mod revision;
mod source;
mod store;
mod watch;

pub use desired::Desired;
pub use desired_revision::DesiredRevision;
pub use driver::Driver;
pub use errors::{ReconcileError, StoreError};
pub use fake_driver::FakeDriver;
pub use git_source::GitSource;
pub use lifecycle::Lifecycle;
pub use local_source::LocalSource;
pub use observed::Observed;
pub use owner::Owner;
pub use plan::{Plan, Reconciler};
pub use ref_::Ref;
pub use resource::{Finalizer, Resource};
pub use resource_id::ResourceId;
pub use resource_key::ResourceKey;
pub use revision::Revision;
pub use source::Source;
pub use store::Store;
pub use watch::{WatchEvent, WatchKind};

#[cfg(test)]
mod tests_for_lifecycle;
#[cfg(test)]
mod tests_for_ownership;
#[cfg(test)]
mod tests_for_reconcile;
#[cfg(test)]
mod tests_for_source;
#[cfg(test)]
mod tests_for_store;
