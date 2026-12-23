use super::*;

pub(super) fn welcome(client: &mut Client, owner: (u64, EntityId)) {
    if client.fog.disabled() {
        client.village.swap_sightings();
    }
    let saved = (client.village.sightings_owner == Some(owner)).then(|| {
        (
            std::mem::take(&mut client.village.animal_sightings),
            std::mem::take(&mut client.village.relic_sightings),
        )
    });
    clear_world(client);
    client.village.sightings_owner = Some(owner);
    if let Some((animals, relics)) = saved {
        client.village.animal_sightings = animals;
        client.village.relic_sightings = relics;
    }
}

pub(super) fn sync_fog(
    village: &mut village::Village,
    fog: &mut crate::fog::Fog,
    state: aoe_protocol::FogState,
) -> bool {
    let revision = state.revision;
    let changed = fog.apply(state);
    refute(village, fog, revision);
    changed
}

/// The whole view of the current subscription replaces the one held.
pub(super) fn receive_fog(client: &mut Client, state: aoe_protocol::FogState) {
    if client.surface_fixture || state.revision != client.revision {
        return;
    }
    super::super::map::fog::minimap(client, &state);
    // Which streamed men are in sight, and so not counted by map cell, follows it.
    client.village.forces_due.set(true);
    let was_disabled = client.fog.disabled();
    if was_disabled != state.disabled {
        client.village.swap_sightings();
    }
    let Client { village, fog, .. } = &mut *client;
    if sync_fog(village, fog, state) {
        client.rendered_frame.invalidate();
        if was_disabled != client.fog.disabled() {
            client.terrain_scene.borrow_mut().take();
        }
    }
}

/// Changes to the held view of the current subscription. False when the view
/// they were made for is not held: server and client no longer agree.
pub(super) fn receive_fog_delta(client: &mut Client, delta: &aoe_protocol::FogDelta) -> bool {
    if client.surface_fixture || delta.revision != client.revision {
        return true;
    }
    let Client { village, fog, .. } = &mut *client;
    if !fog.apply_delta(delta) {
        return false;
    }
    refute(village, fog, delta.revision);
    if delta.changes_tiles() {
        client.rendered_frame.invalidate();
    }
    if let Some(view) = client.fog.view() {
        super::super::map::fog::minimap(client, view);
    }
    true
}

fn refute(village: &mut village::Village, fog: &crate::fog::Fog, revision: u64) {
    // A subscription sends its fog before its animals and relics: those still
    // held are of the last one.
    if village.animal_revision == revision {
        village
            .animal_sightings
            .refute(fog, revision, &village.animals);
    }
    let ground = village
        .relics
        .as_ref()
        .filter(|view| view.revision == revision)
        .map_or(&[][..], |view| view.ground.as_slice());
    village.relic_sightings.refute(fog, revision, ground);
}

pub(super) fn sync_animals(
    client: &mut Client,
    revision: u64,
    tick: aoe_core::Tick,
    animals: Vec<aoe_protocol::AnimalState>,
) {
    if revision != client.revision || tick.0 < client.village.wildlife_tick {
        return;
    }
    let _ = client
        .canvas
        .set_attribute("data-animals", &animals.len().to_string());
    let _ = client.canvas.set_attribute(
        "data-wolves",
        &animals
            .iter()
            .filter(|a| a.kind == aoe_protocol::AnimalKind::Wolf)
            .count()
            .to_string(),
    );
    client.village.wildlife_tick = tick.0;
    client.village.animal_revision = revision;
    client.village.remember_animals(animals);
    client.rendered_frame.invalidate();
    let Client {
        fog,
        units,
        selected,
        village,
        ..
    } = client;
    village
        .animal_sightings
        .refute(fog, revision, &village.animals);
    selected.units.retain(|id| {
        units.contains_key(id)
            || village.animals.iter().any(|a| a.id == *id)
            || village.knows_ground_relic(*id)
    });
}
