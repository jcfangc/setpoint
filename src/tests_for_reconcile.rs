use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
struct App {
    replicas: u32,
}

#[test]
fn reconcile_is_idempotent_and_convergent() {
    let store = Store::new();
    let id = ResourceId::<App>::new("app");
    store
        .create(Resource::new(id.clone()).with_desired(App { replicas: 3 }))
        .unwrap();
    let mut driver = FakeDriver::default();
    assert_eq!(
        store.reconcile(&id, &mut driver).unwrap(),
        Plan::Apply {
            desired: Desired(App { replicas: 3 })
        }
    );
    assert_eq!(
        store.read(&id).unwrap().observed(),
        Some(&Observed(App { replicas: 3 }))
    );
    assert_eq!(store.reconcile(&id, &mut driver).unwrap(), Plan::Noop);
    assert_eq!(driver.apply_count, 1);
}
