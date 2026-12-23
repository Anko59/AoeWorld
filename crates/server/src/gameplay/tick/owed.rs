//! What a tick owes the views its change lists did not serve.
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
    // A person can start to see everything after the tick looked who does: it
    // then listed no changes for them, and their view starts from all buildings.
    if !world.tracks_all_buildings() {
        for session in sessions.values_mut() {
            session.rebuild_buildings |= session.everything;
        }
    }
    if ai_due || changes.is_empty() || !world.fog_disabled() {
        return;
    }
    for session in sessions.values_mut() {
        session.rebuild_buildings |= session.ai && !session.rust_ai;
    }
}
