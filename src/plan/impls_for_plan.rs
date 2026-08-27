use super::{Plan, Reconciler};
use crate::{Lifecycle, Resource};

impl Reconciler {
    pub fn plan<T: Clone + PartialEq>(resource: &Resource<T>) -> Plan<T> {
        if resource.lifecycle() != Lifecycle::Active {
            return Plan::Noop;
        }
        match (resource.desired(), resource.observed()) {
            (Some(desired), Some(observed)) if desired.0 == observed.0 => Plan::Noop,
            (Some(desired), _) => Plan::Apply {
                desired: desired.clone(),
            },
            (None, _) => Plan::Noop,
        }
    }
}
