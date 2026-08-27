use super::FakeDriver;
use crate::Driver;

impl<T> Default for FakeDriver<T> {
    fn default() -> Self {
        Self {
            observed: None,
            apply_count: 0,
            failures_remaining: 0,
        }
    }
}

impl<T: Clone> Driver<T> for FakeDriver<T> {
    type Error = String;

    fn apply(&mut self, desired: &T) -> Result<T, Self::Error> {
        if self.failures_remaining > 0 {
            self.failures_remaining -= 1;
            return Err("fake driver failure".into());
        }
        self.apply_count += 1;
        self.observed = Some(desired.clone());
        Ok(desired.clone())
    }
}
