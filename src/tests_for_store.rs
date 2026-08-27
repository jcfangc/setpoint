use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
struct App {
    replicas: u32,
}

#[test]
fn typed_store_supports_cas_and_watch() {
    let store = Store::new();
    let events = store.watch();
    let id = ResourceId::<App>::new("api");
    assert_eq!(
        store.create(Resource::new(id.clone()).with_desired(App { replicas: 2 })),
        Ok(Revision(1))
    );
    assert_eq!(events.recv().unwrap().kind, WatchKind::Created);
    assert_eq!(
        store.update_cas(&id, Revision(1), |resource| {
            resource.set_desired(App { replicas: 3 })
        }),
        Ok(Revision(2))
    );
    assert!(matches!(
        store.update_cas(&id, Revision(1), |_| {}),
        Err(StoreError::Conflict { .. })
    ));
}

#[test]
fn concurrent_cas_updates_allow_only_one_winner() {
    let store = Store::new();
    let id = ResourceId::<App>::new("app");
    store.create(Resource::new(id.clone())).unwrap();
    let first_store = store.clone();
    let first_id = id.clone();
    let second_store = store.clone();
    let second_id = id.clone();
    let first = std::thread::spawn(move || {
        first_store.update_cas(&first_id, Revision(1), |resource| {
            resource.set_desired(App { replicas: 1 });
        })
    });
    let second = std::thread::spawn(move || {
        second_store.update_cas(&second_id, Revision(1), |resource| {
            resource.set_desired(App { replicas: 2 });
        })
    });
    let results = [first.join().unwrap(), second.join().unwrap()];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(store.read(&id).unwrap().revision(), Revision(2));
}
