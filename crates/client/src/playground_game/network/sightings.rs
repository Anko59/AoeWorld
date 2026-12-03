use super::*;

pub(super) fn welcome(client: &mut Client, owner: (u64, EntityId)) {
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
    // A subscription can send its wildlife snapshot before a fog frame with
    // the same pixels as the last subscription. Its revision still matters.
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
    changed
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
