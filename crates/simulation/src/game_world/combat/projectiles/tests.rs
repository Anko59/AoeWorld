use super::*;
use crate::civilisation::{
    CivilisationRules, NativeBlast, NativeDamage, NativeStatChange, NativeUnitEffect,
};
use crate::{Tech, UnitKind};
use aoe_core::TileRect;

fn trebuchet_blast_world(radius: i32, damage: i32) -> (GameWorld, EntityId) {
    let owner = PlayerId(0);
    let kind = UnitKind::TrebuchetUnpacked;
    let mut profile = CivilisationRules::new(1);
    profile.set_unit_damage(
        kind,
        NativeDamage {
            blast: NativeBlast {
                damage_hundredths: damage,
                attack_level: 1,
                ..Default::default()
            },
            accuracy: Some(100),
            ..Default::default()
        },
    );
    profile.set_stock_unit_effects(
        kind,
        vec![NativeUnitEffect {
            tech: Tech::CastleAge,
            stat: NativeUnitStat::BlastRadius,
            change: NativeStatChange::Add(radius),
        }],
    );
    let mut world = GameWorld::new(Default::default()).unwrap();
    world.set_fog_disabled(true);
    world.set_civilisation_rules(owner, profile).unwrap();
    world
        .insert_building(
            owner,
            BuildingKind::House,
            TileRect::from_xywh(8, 8, 2, 2),
            true,
        )
        .unwrap();
    let shooter = world
        .spawn_kind(owner, kind, WorldPosition::new(26_000, 32_000))
        .unwrap();
    (world, shooter)
}

#[test]
fn researched_blast_hits_allied_units_and_buildings_at_their_friendly_fire_rate() {
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let ally = PlayerId(2);
    let (mut world, shooter) = trebuchet_blast_world(150, -800);
    let mut profile = CivilisationRules::new(2);
    let protection = NativeDamage {
        blast: NativeBlast {
            friendly_fire_hundredths: 50,
            ..Default::default()
        },
        ..Default::default()
    };
    profile.set_unit_damage(UnitKind::Militia, protection.clone());
    profile.set_building_damage(BuildingKind::House, protection);
    world.set_civilisation_rules(ally, profile).unwrap();
    let house = world
        .insert_building(
            ally,
            BuildingKind::House,
            TileRect::from_xywh(32, 32, 2, 2),
            true,
        )
        .unwrap();
    world
        .set_diplomatic_stance(owner, ally, crate::DiplomaticStance::Ally)
        .unwrap();
    let target = world
        .spawn_kind(enemy, UnitKind::Militia, WorldPosition::new(32_256, 33_024))
        .unwrap();
    let neighbour = world
        .spawn_kind(ally, UnitKind::Militia, WorldPosition::new(32_000, 33_024))
        .unwrap();
    let unit_hp = world.unit(neighbour).unwrap().hp;
    let house_hp = world.building(house).unwrap().hp;

    world.complete_research(owner, Tech::CastleAge, &mut Vec::new());
    world.launch_projectile(shooter, target, (20, 0), ProjectileKind::Stone, false);
    let impact = world.projectiles().next().unwrap().impact;
    world.tick = impact;
    world.advance_projectiles(&mut Vec::new());

    assert_eq!(world.unit(neighbour).unwrap().hp, unit_hp - 4);
    assert_eq!(world.building(house).unwrap().hp, house_hp - 4);
    assert!(
        !world
            .diplomacy
            .last_hostile_ticks
            .contains_key(&(owner, ally))
    );
}

#[test]
fn a_saved_shot_preserves_credit_for_its_dead_shooter() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.set_fog_disabled(true);
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let at = |x| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, 32)).unwrap();
    let shooter = w.spawn_kind(own, crate::UnitKind::Archer, at(32)).unwrap();
    let first = w
        .spawn_kind(enemy, crate::UnitKind::Villager, at(34))
        .unwrap();
    let last = w
        .spawn_kind(enemy, crate::UnitKind::Villager, at(36))
        .unwrap();
    w.resolve_hit(
        (shooter, own),
        first,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    w.launch_projectile(shooter, last, (10_000, 0), ProjectileKind::Melee, false);
    w.kill_unit(w.lookup[&shooter]);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(w.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored.pending_combat_deaths(own, &[shooter]),
        vec![shooter]
    );
    let launcher = w.projectile_launcher(w.projectiles().next().unwrap());
    assert!(launcher.is_some());
    for game in [&mut w, &mut restored] {
        assert_eq!(
            game.projectile_launcher(game.projectiles().next().unwrap()),
            launcher
        );
        let impact = game.projectiles().next().unwrap().impact;
        game.tick = impact;
        game.advance_projectiles(&mut Vec::new());
        assert!(game.pending_combat_deaths(own, &[shooter]).is_empty());
        assert_eq!(game.death_combat_records(own, &[shooter])[0].1.kills, 2);
    }
}
