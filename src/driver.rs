use std::fmt;

pub trait Driver<T> {
    type Error: fmt::Display;

    fn apply(&mut self, desired: &T) -> Result<T, Self::Error>;
}
