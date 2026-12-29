//! DAT unit traits: regeneration (109), combat ability (63), damage
//! reflection (118) and bonus damage resistance (24).
use super::*;
use aoe_core::{DiplomaticStance, TileRect};

const OWN: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);

fn world_with(own: CivilisationRules, foe: CivilisationRules) -> GameWorld {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    for (player, rules, x) in [(OWN, own, 15), (FOE, foe, 80)] {
        world.set_civilisation_rules(player, rules).unwrap();
        world
            .insert_building(
                player,
                BuildingKind::House,
                TileRect::from_xywh(x, 70, 2, 2),
                true,
            )
            .unwrap();
    }
    world
        .set_diplomatic_stance(OWN, FOE, DiplomaticStance::Enemy)
        .unwrap();
    world
}

fn traits(edit: impl FnOnce(&mut NativeTraits)) -> NativeTraits {
    let mut traits = NativeTraits::default();
    edit(&mut traits);
    traits
}

#[test]
fn a_restored_wounded_unit_keeps_regenerating_like_the_uninterrupted_run() {
    let mut rules = CivilisationRules::new(1);
    rules.set_unit_traits(UnitKind::Militia, traits(|t| t.regeneration = 1_500));
    let mut world = world_with(rules, CivilisationRules::new(2));
    let militia = world
        .spawn_kind(OWN, UnitKind::Militia, position(30, 30))
        .unwrap();
    let index = world.lookup[&militia];
    world.units[index].state.hp = 10;
    world.note_wounded(OWN, militia);
    let second = u64::from(world.config.tick_hz);
    // Mid-heal: a quarter point gained, the next not yet.
    for _ in 0..10 * second + 3 {
        world.advance();
    }
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for _ in 0..30 * second {
        world.advance();
        restored.advance();
    }
    let hp = world.unit(militia).unwrap().hp;
    assert!(hp > 12, "the uninterrupted unit healed");
    assert_eq!(restored.unit(militia).unwrap().hp, hp);
    assert_eq!(restored.canonical_hash(), world.canonical_hash());
}
