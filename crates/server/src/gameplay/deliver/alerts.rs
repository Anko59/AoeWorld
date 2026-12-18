//! The owner's hierarchy alerts (#2024): only those the session has not yet been sent, once.
use super::{Session, SessionBuild, send};
use aoe_core::{PlayerId, Tick};
use aoe_protocol::{GameplayServerMessage, HierarchyAlert};
use aoe_simulation::GameWorld;
use std::collections::BTreeSet;
use std::sync::Arc;

pub(in crate::gameplay) type Alerts = Arc<Vec<HierarchyAlert>>;

/// The viewer's alerts, shared with the world's log. AI seats read none.
pub(in crate::gameplay) fn view(world: &GameWorld, viewer: PlayerId, ai: bool) -> Option<Alerts> {
    if ai {
        return None;
    }
    world.hierarchy_alerts(viewer).cloned()
}

pub(super) fn deliver(
    session: &mut Session,
    build: &SessionBuild,
    tick: Tick,
    failed: &mut BTreeSet<u64>,
) {
    let Some(log) = &build.alerts else { return };
    if log.last().is_none_or(|last| last.id <= session.alerts_sent) {
        return;
    }
    // The wire carries the newest few; an older unsent one is stale by now.
    let alerts = aoe_core::unseen_alerts(log, session.alerts_sent);
    let newest = alerts.last().map_or(session.alerts_sent, |alert| alert.id);
    let message = GameplayServerMessage::HierarchyAlerts {
        revision: build.revision,
        tick,
        alerts,
    };
    // A full queue leaves the id behind: the next tick sends them with any newer.
    if send(session, message, failed, build.session_id) {
        session.alerts_sent = newest;
    }
}
