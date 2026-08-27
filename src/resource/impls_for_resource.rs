use super::{Finalizer, Resource};
use crate::{Desired, Lifecycle, Observed, Owner, Ref, ResourceId, ResourceKey};

impl<T: Clone> Clone for Resource<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            desired: self.desired.clone(),
            observed: self.observed.clone(),
            revision: self.revision,
            lifecycle: self.lifecycle,
            owner: self.owner.clone(),
            refs: self.refs.clone(),
            finalizer: self.finalizer.clone(),
        }
    }
}

impl<T> Resource<T> {
    pub fn new(id: ResourceId<T>) -> Self {
        Self {
            id,
            desired: None,
            observed: None,
            revision: crate::Revision(0),
            lifecycle: Lifecycle::Active,
            owner: None,
            refs: Vec::new(),
            finalizer: None,
        }
    }

    pub fn id(&self) -> &ResourceId<T> {
        &self.id
    }

    pub fn revision(&self) -> crate::Revision {
        self.revision
    }

    pub fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
    }

    pub fn desired(&self) -> Option<&Desired<T>> {
        self.desired.as_ref()
    }

    pub fn observed(&self) -> Option<&Observed<T>> {
        self.observed.as_ref()
    }

    pub fn owner(&self) -> Option<&ResourceKey> {
        self.owner.as_ref()
    }

    pub fn refs(&self) -> &[ResourceKey] {
        &self.refs
    }

    pub fn with_desired(mut self, desired: T) -> Self {
        self.desired = Some(Desired(desired));
        self
    }

    pub fn with_observed(mut self, observed: T) -> Self {
        self.observed = Some(Observed(observed));
        self
    }

    pub fn set_desired(&mut self, desired: T) {
        self.desired = Some(Desired(desired));
    }

    pub fn set_observed(&mut self, observed: T) {
        self.observed = Some(Observed(observed));
    }

    pub fn owned_by<U>(mut self, owner: Owner<U>) -> Self {
        self.owner = Some(owner.key);
        self
    }

    pub fn referencing<U>(mut self, reference: Ref<U>) -> Self {
        if !self.refs.contains(&reference.key) {
            self.refs.push(reference.key);
        }
        self
    }

    pub fn with_finalizer(mut self, finalizer: Finalizer) -> Self {
        self.finalizer = Some(finalizer);
        self
    }
}
