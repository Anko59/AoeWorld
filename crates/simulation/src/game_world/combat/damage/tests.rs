use super::*;
use crate::civilisation::{
    CivilisationRules, NativeDamage, NativeStatChange, NativeUnitEffect, NativeUnitStat,
};
use crate::{BuildingKind, Tech, UnitKind};
use aoe_core::{Seed, TileCoord, WorldConfig};

#[test]
fn heated_shot_scales_the_listed_ship_class_before_armour() {
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let tower = BuildingKind::WatchTower;
    let ship = UnitKind::FishingShip;
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(1);
    rules.set_building_damage(
        tower,
        NativeDamage {
            attacks: vec![(3, 8), (16, 2)],
            ..Default::default()
        },
    );
    rules.set_building_durability(
        tower,
        vec![NativeUnitEffect {
            tech: Tech::HeatedShot,
            stat: NativeUnitStat::Attack(16),
            change: NativeStatChange::Multiply(20_000),
        }],
    );
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(30, 30))
        .unwrap();
    let mut defender = CivilisationRules::new(2);
    defender.set_unit_damage(
        ship,
        NativeDamage {
            armours: vec![(3, 0), (16, 3)],
            ..Default::default()
        },
    );
    world.set_civilisation_rules(enemy, defender).unwrap();
    // Native hits resolve against the supplied target classes.
    let target = EntityId(500);
    let power = HitPower {
        attack: 8,
        bonus: 0,
        kind: DamageKind::Pierce,
        elevation: false,
        weapon: Some(Weapon::Building(tower, false)),
        area_hundredths: None,
        blows: 1,
        held: false,
    };
    for (mask, expected) in [(0, 8), (Tech::HeatedShot.bit(), 9)] {
        world.economy.players.get_mut(&owner).unwrap().researched = mask;
        assert_eq!(
            world.class_damage(
                owner,
                target,
                &power,
                TargetClasses::Unit(enemy, ship),
                0,
                0
            ),
            Some(expected)
        );
    }
}
