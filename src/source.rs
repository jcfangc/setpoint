use crate::DesiredRevision;

pub trait Source<T> {
    fn current(&self) -> DesiredRevision<T>;
}
