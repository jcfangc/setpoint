use crate::Desired;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Plan<T> {
    Noop,
    Apply { desired: Desired<T> },
}

pub struct Reconciler;

mod impls_for_plan;
