use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
struct App;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Workload;

#[test]
fn ownership_requires_existing_single_owner_and_acyclic_graph() {
    let store = Store::new();
    let app = ResourceId::<App>::new("app");
    let workload = ResourceId::<Workload>::new("workload");
    assert!(matches!(
        store.create(Resource::new(workload.clone()).owned_by(Owner::of(&app))),
        Err(StoreError::OwnerNotFound(_))
    ));
    store.create(Resource::new(app.clone())).unwrap();
    store
        .create(Resource::new(workload.clone()).owned_by(Owner::of(&app)))
        .unwrap();
    assert!(matches!(
        store.transfer_owner(&app, Revision(1), &workload),
        Err(StoreError::OwnershipCycle(_))
    ));
    let other = ResourceId::<App>::new("other");
    store.create(Resource::new(other.clone())).unwrap();
    assert_eq!(
        store.transfer_owner(&workload, Revision(1), &other),
        Ok(Revision(2))
    );
}

#[test]
fn owner_must_be_active_when_child_is_created_or_transferred() {
    let store = Store::new();
    let app = ResourceId::<App>::new("app");
    let child = ResourceId::<Workload>::new("child");
    let other = ResourceId::<App>::new("other");
    store.create(Resource::new(app.clone())).unwrap();
    store.create(Resource::new(other.clone())).unwrap();
    store.request_delete(&app).unwrap();
    assert!(matches!(
        store.create(Resource::new(child.clone()).owned_by(Owner::of(&app))),
        Err(StoreError::OwnerNotActive {
            lifecycle: Lifecycle::Deleting,
            ..
        })
    ));
    store.create(Resource::new(child.clone())).unwrap();
    store.request_delete(&child).unwrap();
    assert!(matches!(
        store.transfer_owner(&child, Revision(2), &app),
        Err(StoreError::OwnerNotActive {
            lifecycle: Lifecycle::Deleting,
            ..
        })
    ));
    assert_eq!(store.read(&other).unwrap().lifecycle(), Lifecycle::Active);
}

#[test]
fn ref_does_not_participate_in_gc() {
    let store = Store::new();
    let app = ResourceId::<App>::new("app");
    let workload = ResourceId::<Workload>::new("workload");
    store.create(Resource::new(app.clone())).unwrap();
    store
        .create(Resource::new(workload.clone()).referencing(Ref::to(&app)))
        .unwrap();
    store.request_delete(&workload).unwrap();
    store.finalize(&workload).unwrap();
    assert_eq!(store.read(&app).unwrap().lifecycle(), Lifecycle::Active);
}
