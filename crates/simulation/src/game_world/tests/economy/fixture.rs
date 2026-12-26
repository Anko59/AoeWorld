pub(crate) use crate::game_world::terrain_fixtures::{flat_fixture, flat_fixture_seeded};

/// Survey legal build sites without leaving an observer that could mask
/// construction sight. Economy fixtures still place through ordinary orders.
pub(crate) fn survey(
    world: &mut crate::GameWorld,
    player: aoe_core::PlayerId,
    center: aoe_core::TileCoord,
    radius: u8,
) {
    // Reserve an ordinary transient ID: observer storage is dense by the
    // sequential entity allocator, so a sentinel ID would allocate 64 GiB.
    let observer = world.allocate_entity_id().expect("survey observer id");
    world.update_observer(observer, Some((player, center, radius)));
    world.update_observer(observer, None);
}

/// Keep exact physical steps and exercise the AI route policy in the
/// presence of a spectator. This isolates routing from movement stride.
pub(crate) fn watch_ai_march(world: &mut crate::GameWorld) {
    let player = aoe_core::PlayerId(1);
    world.set_local_approach(0);
    world.set_human_seats(&[player]);
    world.set_human_views(&[crate::HumanView {
        player,
        region: aoe_core::TileRect::from_xywh(
            0,
            0,
            world.config.width_tiles,
            world.config.height_tiles,
        ),
        unit_zoom: true,
    }]);
}

/// Units that only some civilisations have, imported from the game data for `seat`, which must
/// not be in play yet. Each fights like the built-in kind given and has its own unit class.
pub(crate) fn unique_units<const N: usize>(
    world: &mut crate::GameWorld,
    seat: aoe_core::PlayerId,
    units: [(crate::UnitKind, i16); N],
) -> [crate::UnitKind; N] {
    use crate::civilisation::{CivilisationRules, ImportedUnit};
    let mut rules = CivilisationRules::new(9);
    let mut slot = 0;
    let kinds = units.map(|(like, unit_class)| {
        let kind = crate::UnitKind::from_imported_land(slot).unwrap();
        let mut combat = *crate::unit_combat(like);
        combat.kind = kind;
        combat.training = None;
        rules.add_imported_unit(ImportedUnit {
            native_id: 3_000 + slot as u16,
            name: format!("Unique unit {slot}"),
            age: crate::Age::Castle,
            combat,
            training_sites: vec![],
            required: None,
            counted_prerequisites: None,
            projectile: None,
            windup_millis: None,
            range_hundredths: [0, 100 * u16::from(combat.range)],
            death_millis: None,
            unit_class,
            stat_effects: vec![],
        });
        slot += 1;
        kind
    });
    world.set_civilisation_rules(seat, rules).unwrap();
    kinds
}
