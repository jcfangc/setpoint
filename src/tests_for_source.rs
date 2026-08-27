use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
struct App {
    replicas: u32,
}

#[test]
fn source_revision_change_and_rollback_are_normal_inputs() {
    let id = ResourceId::<App>::new("app");
    let mut source = LocalSource::new("revision-a");
    source.upsert(id.clone(), App { replicas: 1 });
    assert_eq!(source.current().revision, "revision-a");
    source.set_revision("revision-b");
    source.upsert(id.clone(), App { replicas: 2 });
    assert_eq!(
        source.current().resources[0].1,
        Desired(App { replicas: 2 })
    );
    source.set_revision("revision-a");
    source.upsert(id, App { replicas: 1 });
    assert_eq!(source.current().revision, "revision-a");
    assert_eq!(
        source.current().resources[0].1,
        Desired(App { replicas: 1 })
    );
}
