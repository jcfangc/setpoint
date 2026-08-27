use super::StoreState;
use crate::{Lifecycle, ResourceKey, StoreError, WatchEvent};
use std::collections::HashSet;

pub(crate) fn emit(state: &mut StoreState, event: WatchEvent) {
    state
        .watchers
        .retain(|watcher| watcher.send(event.clone()).is_ok());
}

pub(crate) fn validate_owner(
    state: &StoreState,
    child: &ResourceKey,
    owner: Option<&ResourceKey>,
) -> Result<(), StoreError> {
    let Some(owner) = owner else {
        return Ok(());
    };
    let owner_resource = state
        .resources
        .get(owner)
        .ok_or_else(|| StoreError::OwnerNotFound(owner.clone()))?;
    if owner_resource.lifecycle != Lifecycle::Active {
        return Err(StoreError::OwnerNotActive {
            key: owner.clone(),
            lifecycle: owner_resource.lifecycle,
        });
    }
    if owner == child {
        return Err(StoreError::OwnershipCycle(child.clone()));
    }
    let mut cursor = Some(owner.clone());
    let mut visited = HashSet::new();
    while let Some(key) = cursor {
        if !visited.insert(key.clone()) {
            return Err(StoreError::OwnershipCycle(key));
        }
        if &key == child {
            return Err(StoreError::OwnershipCycle(child.clone()));
        }
        let resource = state
            .resources
            .get(&key)
            .expect("owner chain was validated before traversal");
        if resource.lifecycle != Lifecycle::Active {
            return Err(StoreError::OwnerNotActive {
                key,
                lifecycle: resource.lifecycle,
            });
        }
        cursor = resource.owner.clone();
    }
    Ok(())
}

pub(crate) fn mark_deleting(state: &mut StoreState, key: &ResourceKey) -> Result<(), StoreError> {
    let children: Vec<_> = state
        .resources
        .values()
        .filter(|resource| resource.owner.as_ref() == Some(key))
        .map(|resource| resource.key.clone())
        .collect();
    let resource = state
        .resources
        .get_mut(key)
        .ok_or_else(|| StoreError::NotFound(key.clone()))?;
    if resource.lifecycle == Lifecycle::Active {
        resource.lifecycle = Lifecycle::Deleting;
        resource.revision = crate::Revision(resource.revision.0 + 1);
        let revision = resource.revision;
        emit(
            state,
            WatchEvent {
                key: key.clone(),
                revision,
                kind: crate::WatchKind::Deleting,
            },
        );
    }
    for child in children {
        mark_deleting(state, &child)?;
    }
    Ok(())
}
