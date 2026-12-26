//! Persistent connection diagnostics and world replacement.
use super::*;
use aoe_protocol::GameplayBuildingState;

pub(super) fn set_controller_ready(client: &Client, ready: bool) {
    if let Some(playground) = client.document.get_element_by_id("playground") {
        let _ = playground.set_attribute(
            "data-controller-ready",
            if ready { "true" } else { "false" },
        );
    }
}

/// Forgets the resume token: the next connection is a new controller.
pub(super) fn forget_session(client: &mut Client) {
    crate::building_ui::content::clear_civilisation_world(
        super::super::village::building_panel::refresh_catalog,
    );
    client.token = None;
    // A spectator beside the player's own window shares its stored token.
    if !client.watching.spectator {
        storage::save_token(None);
    }
    set_controller_ready(client, false);
}

pub(super) fn record_close(client: &mut Client, event: &Event) {
    set_controller_ready(client, false);
    village::construction::strategic::connection_reset(client);
    let reason = js_sys::Reflect::get(&event, &JsValue::from_str("reason"))
        .ok()
        .and_then(|v| v.as_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "The connection to the server was lost.".to_owned());
    match &mut client.last_error {
        Some(error) if !error.contains(&reason) => {
            error.push(' ');
            error.push_str(&reason);
        }
        Some(_) => {}
        None => client.last_error = Some(reason),
    }
    client.status = "reconnecting".to_owned();
    client.socket = None;
}

pub(super) fn reconnect(client: &mut Client, status: &str) {
    village::construction::strategic::connection_reset(client);
    client.status = status.to_owned();
    client.last_error = Some(status.to_owned());
    client.resources.clear();
    if let Some(socket) = &client.socket {
        let _ = socket.close();
    }
}

// The pieces of a connection's world that a new Welcome or a WorldReset drops.
pub(super) fn clear_world(client: &mut Client) {
    client.capture.current_view = false;
    client.capture.snapshot_revision = None;
    client.terrain_scene.get_mut().take();
    client.resources.clear();
    client.fog.clear();
    if !client.surface_fixture {
        map::clear_terrain_cache(client);
    }
    client.units.clear();
    client.streamed_region = None;
    client.village = Default::default();
    village::diplomacy::clear();
    village::construction::editor::clear();
    client.selected = Default::default();
    let tick_hz = client.config.tick_hz;
    client.presentation.reset(tick_hz);
    client.rendered_frame.clear();
    let chunks = map::heights::settle_counts(client);
    capture::update(client, chunks);
}

/// What removed buildings leave, from their last known state. A wall that made
/// way for a gate or for stone leaves nothing.
fn leave_rubble(
    client: &mut Client,
    removals: &[EntityId],
    changed: &[GameplayBuildingState],
    tick: u64,
) {
    for id in removals {
        let retained = &client.village.buildings;
        if let Ok(index) = retained.binary_search_by_key(id, |b| b.id) {
            let b = &retained[index];
            if client.village.rubble.len() < aoe_protocol::MAX_ECONOMY_BUILDINGS
                && !crate::alerts::replaced(b, changed)
                && (b.kind != aoe_protocol::BuildingKind::Farm
                    || b.food_remaining.is_some_and(|food| food > 0))
            {
                let life = map::scene::rubble_ticks(client, b);
                let b = b.clone();
                client
                    .village
                    .rubble
                    .push((b, tick..tick.saturating_add(life)));
            }
        }
    }
}

/// Remembers when each shooter last released, so its animation can be phased
/// to the shot. Entries of idle shooters expire after half a minute.
pub(super) fn record_shots(
    village: &mut village::Village,
    projectiles: &[aoe_protocol::ProjectileState],
    tick: u64,
    hz: u32,
) {
    let particles = &mut village.projectile_particles;
    particles.retain(|_, shot| tick.saturating_sub(shot.impact.0) < u64::from(hz) * 2);
    for shot in projectiles {
        if let Some(attacker) = shot.attacker {
            let last = village.last_shot.entry(attacker).or_insert(shot.launched.0);
            *last = (*last).max(shot.launched.0);
        }
        if let aoe_protocol::ProjectileKind::Native(id) = shot.kind {
            let (muzzle, impact) = aoe_assets::catalog::units::projectile_effects(id);
            if muzzle.is_some() || impact.is_some() {
                particles.insert(shot.id, *shot);
            }
        }
    }
    village
        .last_shot
        .retain(|_, launched| tick.saturating_sub(*launched) < 600);
}

/// Takes in the buildings a message changed or removed. False, with nothing
/// changed, when the list would outgrow its limit.
pub(super) fn change_buildings(
    client: &mut Client,
    changed: Vec<GameplayBuildingState>,
    removals: &[EntityId],
    tick: u64,
) -> bool {
    let Some(gone) = removed_buildings(&client.village.buildings, &changed, removals) else {
        return false;
    };
    leave_rubble(client, &gone, &changed, tick);
    village::production::refresh_changed_queue(client, &changed);
    let rows = &client.village.buildings;
    let old = |id: EntityId| rows.binary_search_by_key(&id, |b| b.id).ok();
    let mut before: Vec<_> = changed
        .iter()
        .map(|b| b.id)
        .chain(gone.iter().copied())
        .collect();
    before.sort_unstable();
    let before: Vec<_> = before
        .into_iter()
        .filter_map(old)
        .map(|i| rows[i].clone())
        .collect();
    map::scene::buildings_changed(client, &before, &changed);
    merge_buildings(&mut client.village.buildings, changed, &gone);
    true
}

/// The kept buildings that `removals` takes away, or none when the list would
/// outgrow its limit. A building both changed and removed stays.
pub(in super::super) fn removed_buildings(
    rows: &[GameplayBuildingState],
    changed: &[GameplayBuildingState],
    removals: &[EntityId],
) -> Option<Vec<EntityId>> {
    let kept =
        |rows: &[GameplayBuildingState], id| rows.binary_search_by_key(&id, |b| b.id).is_ok();
    let added = changed.iter().filter(|b| !kept(rows, b.id)).count();
    let gone: Vec<_> = removals
        .iter()
        .copied()
        .filter(|&id| kept(rows, id) && !kept(changed, id))
        .collect();
    (rows.len() + added - gone.len() <= aoe_protocol::MAX_RETAINED_BUILDINGS).then_some(gone)
}

/// Writes changes into the kept list in place. A late match keeps 180,000
/// buildings while a few change every tick, so the others are never copied.
/// Every list is ordered by ID.
pub(in super::super) fn merge_buildings(
    rows: &mut Vec<GameplayBuildingState>,
    changed: Vec<GameplayBuildingState>,
    gone: &[EntityId],
) {
    if !gone.is_empty() {
        rows.retain(|b| gone.binary_search(&b.id).is_err());
    }
    let kept = rows.len();
    for next in changed {
        match rows[..kept].binary_search_by_key(&next.id, |b| b.id) {
            Ok(i) => rows[i] = next,
            Err(_) => rows.push(next),
        }
    }
    // New buildings mostly have the highest IDs. Those that don't form a second
    // ordered run, which this sort merges in one pass.
    if kept > 0 && rows.get(kept).is_some_and(|b| b.id < rows[kept - 1].id) {
        aoe_core::sort_by_u64(rows, |b| u64::from(b.id.0));
    }
}

/// The camera moved: `entered` came into view and `left` went out of it, and
/// all else the client holds stays, under the new revision.
pub(super) fn move_view(
    client: &mut Client,
    revision: u64,
    tick: u64,
    entered: &[aoe_protocol::GameplayUnitState],
    left: Vec<EntityId>,
) {
    if revision < client.revision {
        return;
    }
    client.revision = revision;
    if !client.presentation.receive(tick, now()) {
        return;
    }
    client.capture.snapshot_revision = Some(revision);
    client.village.tick = tick;
    replace_units(client, tick, entered, left);
    subscription::received(client, revision);
}

/// Takes `gone` out of the units held and remembers `states`.
pub(super) fn replace_units(
    client: &mut Client,
    tick: u64,
    states: &[aoe_protocol::GameplayUnitState],
    gone: Vec<EntityId>,
) {
    for id in gone {
        client.village.idle_villagers.remove(id);
        client.village.idle_military.remove(id);
        client.units.remove(&id);
        client.selected.units.retain(|selected| *selected != id);
        client.presentation.remove(id);
    }
    if !states.iter().all(|unit| remember(client, unit, tick)) {
        reconnect(client, "unit table full; reconnect required");
    }
}
