use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
struct App {
    replicas: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Workload;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Instance;

#[test]
fn deleting_owner_marks_and_finalizes_children_before_owner() {
    let store = Store::new();
    let app = ResourceId::<App>::new("app");
    let workload = ResourceId::<Workload>::new("workload");
    let instance = ResourceId::<Instance>::new("instance");
    store.create(Resource::new(app.clone())).unwrap();
    store
        .create(Resource::new(workload.clone()).owned_by(Owner::of(&app)))
        .unwrap();
    store
        .create(Resource::new(instance.clone()).owned_by(Owner::of(&workload)))
        .unwrap();
    store.request_delete(&app).unwrap();
    assert_eq!(
        store.read(&instance).unwrap().lifecycle(),
        Lifecycle::Deleting
    );
    assert!(matches!(
        store.finalize(&app),
        Err(StoreError::ChildrenStillExist(_))
    ));
    store.finalize(&instance).unwrap();
    store.finalize(&workload).unwrap();
    assert_eq!(store.finalize(&app), Ok(Lifecycle::Deleted));
    assert_eq!(store.finalize(&app), Ok(Lifecycle::Deleted));
}

#[test]
fn failed_finalizer_is_retryable_and_persistent() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_for_finalizer = attempts.clone();
    let finalizer: Finalizer = Arc::new(move || {
        let attempt = attempts_for_finalizer.fetch_add(1, Ordering::SeqCst);
        if attempt == 0 {
            Err("external system unavailable".into())
        } else {
            Ok(())
        }
    });
    let store = Store::new();
    let id = ResourceId::<App>::new("app");
    store
        .create(Resource::new(id.clone()).with_finalizer(finalizer))
        .unwrap();
    store.request_delete(&id).unwrap();
    assert!(matches!(
        store.finalize(&id),
        Err(StoreError::FinalizationFailed { .. })
    ));
    assert_eq!(store.finalize(&id), Ok(Lifecycle::Deleted));
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
}

#[test]
fn finalizer_can_read_store_without_deadlocking() {
    let store = Store::new();
    let id = ResourceId::<App>::new("app");
    let store_for_finalizer = store.clone();
    let id_for_finalizer = id.clone();
    let finalizer: Finalizer = Arc::new(move || {
        assert_eq!(
            store_for_finalizer
                .read(&id_for_finalizer)
                .unwrap()
                .lifecycle(),
            Lifecycle::Deleting
        );
        Ok(())
    });
    store
        .create(Resource::new(id.clone()).with_finalizer(finalizer))
        .unwrap();
    store.request_delete(&id).unwrap();
    assert_eq!(store.finalize(&id), Ok(Lifecycle::Deleted));
}
