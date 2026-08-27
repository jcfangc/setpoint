#[derive(Clone, Debug)]
pub struct FakeDriver<T> {
    observed: Option<T>,
    pub apply_count: usize,
    pub failures_remaining: usize,
}

mod impls_for_fake_driver;
