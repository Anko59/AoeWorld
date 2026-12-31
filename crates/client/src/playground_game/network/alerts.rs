//! Tells the minimap what struck the viewer's own units and buildings, from one
//! tick and before it is applied: the retained state is what was known.
use super::*;
use crate::alerts::{answered, building_hit, building_lost, hunting, replaced, unit_hit};
use aoe_protocol::{GameplayBuildingState, HitState};

/// Remembers what the player removes himself: its loss is no alert.
pub(in super::super) fn sent(client: &mut Client, message: &GameplayClientMessage) {
    let removed: &[EntityId] = match message {
        GameplayClientMessage::DeleteOrder { entity_ids, .. } => entity_ids,
        GameplayClientMessage::CancelConstructionOrder { building_id, .. } => {
            std::slice::from_ref(building_id)
        }
        _ => return,
    };
    let tick = client.village.tick;
    let tick_hz = client.config.tick_hz;
    let deleted = &mut client.village.deleted;
    deleted.retain(|_, sent| answered(*sent, tick, tick_hz));
    deleted.extend(removed.iter().map(|id| (*id, tick)));
}

/// Work is proportional to the changes of the tick, never to the kingdom.
pub(super) fn tell(
    client: &Client,
    tick: u64,
    units: &[GameplayUnitState],
    buildings: &[GameplayBuildingState],
    lost: &[EntityId],
) {
    // Alarms tell a player of his own losses; a watcher has none.
    if client.watching.spectator {
        return;
    }
    let owner = village::owner(client);
    let tick_hz = client.config.tick_hz;
    let building = |id: EntityId| {
        let known = &client.village.buildings;
        let index = known.binary_search_by_key(&id, |b| b.id).ok()?;
        known.get(index)
    };
    // By the viewer's own side, or by game. A striker the client never heard of
    // is hidden or off the camera: an enemy, or a wolf.
    let harmless = |hit: &HitState| {
        let id = hit.attacker;
        let unit = client.units.get(&id).map(|unit| unit.player);
        if let Some(player) = unit.or_else(|| building(id).map(|b| b.player)) {
            return player == owner;
        }
        client.village.game.contains(&id)
    };
    // A unit carries its last hit for life: an old one needs no lookup.
    let recent = |hit: HitState| tick.saturating_sub(hit.tick.0) <= u64::from(tick_hz);
    let deleted = |id: &EntityId| {
        let order = client.village.deleted.get(id);
        order.is_some_and(|sent| answered(*sent, tick, tick_hz))
    };
    let mut places: Vec<[f64; 2]> = Vec::new();
    places.extend(
        units
            .iter()
            .filter(|unit| unit.player == owner && unit.last_hit.is_some_and(recent))
            .filter_map(|unit| {
                let hunted =
                    |hit: &HitState| hunting(unit) && unit.hunt_target == Some(hit.attacker);
                let known = client.units.get(&unit.id);
                unit_hit(known, unit, |hit| hunted(hit) || harmless(hit))
            }),
    );
    places.extend(
        buildings
            .iter()
            .filter(|told| told.player == owner && told.last_hit.is_some())
            .filter_map(|told| building_hit(building(told.id), told, harmless)),
    );
    places.extend(
        lost.iter()
            .filter(|id| !deleted(id))
            .filter_map(|id| building(*id))
            .filter(|known| known.player == owner)
            .filter_map(|known| {
                let place = building_lost(known, tick, tick_hz, harmless)?;
                (!replaced(known, buildings)).then_some(place)
            }),
    );
    if places.is_empty() {
        return;
    }
    // A covered scene shows no fight, wherever its camera stands.
    if !strategic::active(client) && !controls::navigation::overview_active() {
        places.retain(|place| !on_screen(client, *place));
    }
    if !places.is_empty() {
        controls::navigation::navigation_hits(places.as_flattened());
    }
}

/// Keeps the owner's hierarchy alerts and stars the urgent ones on the minimap, as a battle is.
/// A new subscription sends the log again: only ids above the newest held are new.
pub(super) fn hierarchy(
    client: &mut Client,
    revision: u64,
    alerts: &[aoe_protocol::HierarchyAlert],
) {
    // These reports say "your"; a watcher gets none.
    if revision != client.revision || client.watching.spectator {
        return;
    }
    let seen = client.village.hierarchy_alerts.last().map_or(0, |a| a.id);
    // Ids restart with a new world.
    if alerts.last().is_some_and(|newest| newest.id < seen) {
        client.village.hierarchy_alerts.clear();
        return hierarchy(client, revision, alerts);
    }
    let fresh: Vec<_> = alerts.iter().filter(|alert| alert.id > seen).collect();
    let (tick, hz) = (client.village.tick, u64::from(client.config.tick_hz).max(1));
    // The far view keeps a dead Captain's medallion where he fell for a minute.
    for alert in &fresh {
        report(alert, tick, hz);
        let age = tick.saturating_sub(alert.tick.0);
        tell_feed(alert, age * 1000 / hz);
        if alert.kind == aoe_protocol::AlertKind::ManagerKilled
            && age <= 60 * hz
            && alert.role == Some(aoe_protocol::AlertRole::Captain)
        {
            let [x, y] = [alert.place.tile.x, alert.place.tile.y].map(|n| f64::from(n) + 0.5);
            controls::navigation::navigation_fallen(x, y);
        }
    }
    let mut places: Vec<[f64; 2]> = fresh
        .iter()
        .filter(|alert| alert.urgency == aoe_protocol::AlertUrgency::Urgent)
        .map(|alert| [alert.place.tile.x, alert.place.tile.y].map(|n| f64::from(n) + 0.5))
        .collect();
    let log = &mut client.village.hierarchy_alerts;
    log.extend(fresh.into_iter().cloned());
    if log.len() > aoe_protocol::MAX_HIERARCHY_ALERTS {
        log.drain(..log.len() - aoe_protocol::MAX_HIERARCHY_ALERTS);
    }
    if !strategic::active(client) && !controls::navigation::overview_active() {
        places.retain(|place| !on_screen(client, *place));
    }
    if !places.is_empty() {
        controls::navigation::navigation_stars(places.as_flattened());
    }
}

fn tell_feed(alert: &aoe_protocol::HierarchyAlert, age_ms: u64) {
    let role = alert.role.map(|role| format!("{role:?}"));
    controls::navigation::navigation_alert(
        alert.id as f64,
        &format!("{:?}", alert.kind),
        &format!("{:?}", alert.urgency),
        role.as_deref().unwrap_or(""),
        &alert.text,
        f64::from(alert.place.tile.x),
        f64::from(alert.place.tile.y),
        age_ms as f64,
    );
}

/// Seconds after which an alert is history, not a report.
const REPORT_WINDOW_SECONDS: u64 = 10;

/// What the far view reports of one alert: its kind, place, words and age in ms.
/// An attack on a manager, his death or a town lost; orders and ungoverned
/// provinces are none. A new subscription sends the old log again: only news is
/// a report, and it is as old as the alert, not as old as the message.
pub(super) fn report_of(
    alert: &aoe_protocol::HierarchyAlert,
    tick: u64,
    hz: u64,
) -> Option<(&'static str, [f64; 2], String, u64)> {
    use aoe_protocol::AlertKind;
    let age = tick.saturating_sub(alert.tick.0);
    if age > REPORT_WINDOW_SECONDS * hz {
        return None;
    }
    let who = alert.role.map_or("Army", |role| role.title());
    let (kind, label) = match alert.kind {
        AlertKind::ManagerAttacked => ("attacked", format!("{who} attacked")),
        AlertKind::ArmyApproaching => ("attacked", "Army approaching".to_owned()),
        AlertKind::ArmyHungry => ("attacked", "Soldiers hungry".to_owned()),
        AlertKind::ManagerKilled => (
            "killed",
            format!(
                "{} killed",
                alert.role.map_or("Manager", |role| role.title())
            ),
        ),
        AlertKind::SeatCaptured => ("captured", "Seat captured".to_owned()),
        AlertKind::KingKilled => ("killed", "King killed".to_owned()),
        AlertKind::KingdomTaken => ("conquered", "Kingdom taken".to_owned()),
        AlertKind::TownLost => ("lost", "Town Center lost".to_owned()),
        _ => return None,
    };
    let place = [alert.place.tile.x, alert.place.tile.y].map(|n| f64::from(n) + 0.5);
    Some((kind, place, label, age * 1000 / hz))
}

fn report(alert: &aoe_protocol::HierarchyAlert, tick: u64, hz: u64) {
    if let Some((kind, [x, y], label, age)) = report_of(alert, tick, hz) {
        controls::navigation::navigation_report(kind, x, y, &label, age as f64);
    }
}

fn on_screen(client: &Client, place: [f64; 2]) -> bool {
    let [x, y] = place.map(|value| value.floor() as i32);
    // Land that is not loaded has no height: the camera's own plane is nearer
    // to it than sea level.
    let point = if map::terrain_tile(client, x, y).is_some() {
        let height = map::elevation_at_world(client, place);
        client.camera.world_to_screen_at_height(place, height)
    } else {
        strategic::screen_position(client, place)
    };
    let [width, height] = client.camera.viewport;
    (0.0..width).contains(&point.x) && (0.0..height).contains(&point.y)
}
