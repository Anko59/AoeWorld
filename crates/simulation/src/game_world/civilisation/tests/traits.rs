//! DAT unit traits: regeneration (109), combat ability (63), damage
//! reflection (118) and bonus damage resistance (24).
use super::*;
use aoe_core::{CombatStance, DiplomaticStance, TileRect};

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

/// HP the Knight and the Militia lose when the Militia lands its first blow.
fn first_blow(own: CivilisationRules, foe: CivilisationRules) -> (u16, u16) {
    let mut world = world_with(own, foe);
    let militia = world
        .spawn_kind(OWN, UnitKind::Militia, position(30, 30))
        .unwrap();
    let knight = world
        .spawn_kind(FOE, UnitKind::Knight, position(31, 30))
        .unwrap();
    world
        .issue_stance(FOE, &[knight], CombatStance::NoAttack)
        .unwrap();
    let (knight_hp, militia_hp) = (
        world.unit(knight).unwrap().hp,
        world.unit(militia).unwrap().hp,
    );
    world.issue_attack(OWN, militia, knight).unwrap();
    for _ in 0..300 {
        world.advance();
        let hp = world.unit(knight).unwrap().hp;
        if hp < knight_hp {
            return (knight_hp - hp, militia_hp - world.unit(militia).unwrap().hp);
        }
    }
    panic!("the Militia never hit the Knight");
}

/// The Militia carries a native profile so its blows use DAT classes:
/// melee 4 and a cavalry bonus of 10 (class 8).
fn militia_rules(abilities: i32) -> CivilisationRules {
    let mut rules = CivilisationRules::new(1);
    rules.set_unit_damage(
        UnitKind::Militia,
        NativeDamage {
            attacks: vec![(4, 4), (8, 10)],
            ..NativeDamage::default()
        },
    );
    rules.set_unit_traits(UnitKind::Militia, traits(|t| t.ability = abilities));
    rules
}

fn knight_rules(edit: impl FnOnce(&mut NativeTraits)) -> CivilisationRules {
    let mut rules = CivilisationRules::new(2);
    rules.set_unit_damage(
        UnitKind::Knight,
        NativeDamage {
            base_armour: 1_000,
            armours: vec![(4, 2), (3, 2), (8, 0)],
            ..NativeDamage::default()
        },
    );
    rules.set_unit_traits(UnitKind::Knight, traits(edit));
    rules
}

#[test]
fn armour_ignoring_attacks_skip_melee_armour_unless_resisted() {
    let melee = crate::unit_combat(UnitKind::Knight).melee_armour;
    assert!(melee > 0, "the stock Knight has melee armour to ignore");
    let (plain, _) = first_blow(militia_rules(0), knight_rules(|_| {}));
    let (bypass, _) = first_blow(militia_rules(100), knight_rules(|_| {}));
    assert_eq!(bypass, plain + melee as u16);
    let (resisted, _) = first_blow(militia_rules(100), knight_rules(|t| t.ability = 200));
    assert_eq!(resisted, plain);
}

#[test]
fn bonus_damage_resistance_scales_only_bonus_classes() {
    let (plain, _) = first_blow(militia_rules(0), knight_rules(|_| {}));
    let (halved, _) = first_blow(militia_rules(0), knight_rules(|t| t.bonus_resistance = 50));
    // Bonus class 8 deals 10; half of it is resisted.
    assert_eq!(plain - halved, 5);
}

#[test]
fn reflected_melee_damage_hurts_the_attacker() {
    let (dealt, taken) = first_blow(militia_rules(0), knight_rules(|_| {}));
    assert_eq!(taken, 0);
    let (dealt_again, reflected) =
        first_blow(militia_rules(0), knight_rules(|t| t.reflection = 50));
    assert_eq!(dealt_again, dealt);
    assert_eq!(reflected, dealt / 2);
}

fn regenerating_militia(rules: CivilisationRules, research: bool) -> (u16, u16) {
    let mut world = world_with(rules, CivilisationRules::new(2));
    let militia = world
        .spawn_kind(OWN, UnitKind::Militia, position(30, 30))
        .unwrap();
    let index = world.lookup[&militia];
    world.units[index].state.hp = 10;
    world.note_wounded(OWN, militia);
    if research {
        world.complete_research(OWN, Tech::CastleAge, &mut Vec::new());
    }
    for _ in 0..60 * u64::from(world.config.tick_hz) {
        world.advance();
    }
    (
        world.unit(militia).unwrap().hp,
        world.unit(militia).unwrap().max_hp,
    )
}

#[test]
fn regeneration_heals_its_rate_per_minute_up_to_full_health() {
    let mut rules = CivilisationRules::new(1);
    rules.set_unit_traits(UnitKind::Militia, traits(|t| t.regeneration = 1_500));
    assert_eq!(regenerating_militia(rules, false).0, 25);
    let mut rules = CivilisationRules::new(1);
    rules.set_unit_traits(UnitKind::Militia, traits(|t| t.regeneration = 1_000_000));
    let (hp, max) = regenerating_militia(rules, false);
    assert_eq!(hp, max);
}

#[test]
fn researched_regeneration_heals_units_wounded_before_the_research() {
    let mut rules = CivilisationRules::new(1);
    rules.set_stock_unit_effects(
        UnitKind::Militia,
        vec![NativeUnitEffect {
            tech: Tech::CastleAge,
            stat: NativeUnitStat::Regeneration,
            change: NativeStatChange::Add(3_000),
        }],
    );
    assert_eq!(regenerating_militia(rules.clone(), false).0, 10);
    assert_eq!(regenerating_militia(rules, true).0, 40);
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
