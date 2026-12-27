//! Building deltas against a session's delivered baseline.
use super::super::economy::building_in_camera;
use super::super::fanout::Buildings;
use super::super::sight::Sight;
use super::{Session, session::Subscription};
use aoe_core::EntityId;
use aoe_protocol::GameplayBuildingState;

pub(super) struct BuildingDiff {
    pub(super) changed: Vec<GameplayBuildingState>,
    pub(super) removals: Vec<EntityId>,
    /// One message could not hold everything: the next one continues.
    pub(super) more: bool,
}

impl BuildingDiff {
    pub(super) fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removals.is_empty()
    }

    /// The client was sent these changes: the baseline now holds them.
    pub(super) fn settle(self, session: &mut Session) {
        for state in self.changed {
            session.resident_buildings.insert(state.id, state);
        }
        for id in self.removals {
            session.resident_buildings.remove(&id);
        }
        session.rebuild_buildings = self.more;
    }
}

/// Work inside a building of a far view: nothing there draws it, and every
/// site and queue of the world moves on every tick.
fn only_work_moved(held: &GameplayBuildingState, now: &GameplayBuildingState) -> bool {
    held.construction == now.construction
        && held.player == now.player
        && held.kind == now.kind
        && held.age == now.age
        && held.footprint == now.footprint
        && held.last_hit == now.last_hit
        && held.flags == now.flags
        // A capital may stay occupied while its King leaves or a Steward
        // enters. Keep the roster current without sending each healing tick.
        && held.garrison.iter().map(|g| g.id).eq(now.garrison.iter().map(|g| g.id))
}

/// What changed, at most `limit` entries: the wire's bound of one message.
pub(super) fn diff(
    session: &Session,
    subscription: Subscription,
    buildings: &Buildings,
    sight: Sight,
    limit: usize,
) -> BuildingDiff {
    let held = &session.resident_buildings;
    let mut changed = Vec::new();
    let mut removals = Vec::new();
    // Who sees everything holds the far view's every building, or its own
    // and those in the camera.
    let far = sight.all && !subscription.unit_zoom && !session.ai;
    let in_view = |state: &GameplayBuildingState| {
        !sight.all || far || building_in_camera(state, session.viewer, subscription.region)
    };
    let same = |state: &GameplayBuildingState| {
        held.get(&state.id).is_some_and(|old| {
            old == state || (far && state.player != session.viewer && only_work_moved(old, state))
        })
    };
    match buildings {
        Buildings::Full(known, private) => {
            changed = private
                .values()
                .chain(known.values())
                .filter(|state| in_view(state) && !same(state))
                .take(limit + 1)
                .cloned()
                .collect();
            let known_state = |id| private.get(id).or_else(|| known.get(id));
            removals = held
                .keys()
                .filter(|id| known_state(*id).is_none_or(|state| !in_view(state)))
                .take(limit + 1)
                .copied()
                .collect();
        }
        Buildings::Changes(changes) => {
            for (id, known) in changes {
                match known {
                    Some(state) if in_view(state) => {
                        if !same(state) {
                            changed.push(state.clone());
                        }
                    }
                    // Gone, or no longer his and out of the camera.
                    _ if held.contains_key(id) => removals.push(*id),
                    _ => {}
                }
            }
        }
    }
    // One delivery stays within the wire bound. Retain only what was sent;
    // a full rebuild next tick supplies the rest, including after queue pressure.
    let more = changed.len() + removals.len() > limit;
    removals.truncate(limit);
    changed.truncate(limit - removals.len());
    if matches!(buildings, Buildings::Full(_, private) if !private.is_empty()) {
        // Admit owned plans first when the batch is full, then put the
        // selected changes in the ID order required by the wire format.
        changed.sort_unstable_by_key(|state| state.id);
    }
    BuildingDiff {
        changed,
        removals,
        more,
    }
}
