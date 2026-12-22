//! What a tick owes the views it skips.
use super::super::Session;
use aoe_core::EntityId;
use aoe_simulation::GameWorld;
use std::collections::{BTreeMap, BTreeSet};

/// In a world without fog the building changes are taken every tick, but a
/// socket AI is shown only some of them: its next view starts from all buildings.
pub(super) fn owe_buildings(
    sessions: &mut BTreeMap<u64, Session>,
    world: &GameWorld,
    ai_due: bool,
    changes: &BTreeSet<EntityId>,
) {
    if ai_due || changes.is_empty() || !world.fog_disabled() {
        return;
    }
    for session in sessions.values_mut() {
        session.rebuild_buildings |= session.ai && !session.rust_ai;
    }
}
