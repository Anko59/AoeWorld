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
fn saved_projectiles_keep_their_blast_research_from_launch() {
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let (mut world, shooter) = trebuchet_blast_world(50, 100);
    let centre = WorldPosition::new(32_000, 32_000);
    let target = world.spawn_kind(enemy, UnitKind::Militia, centre).unwrap();
    let neighbour = world
        .spawn_kind(enemy, UnitKind::Militia, WorldPosition::new(32_000, 32_420))
        .unwrap();
    let hp = world.unit(neighbour).unwrap().hp;

    world.launch_projectile(shooter, target, (8, 0), ProjectileKind::Stone, false);
    world.complete_research(owner, Tech::CastleAge, &mut Vec::new());
    world.tick = Tick(world.tick.0 + 1);
    world.launch_projectile(shooter, target, (8, 0), ProjectileKind::Stone, false);
    let mut shots = world.projectiles();
    let first = *shots.next().unwrap();
    let second = *shots.next().unwrap();
    assert!(first.native.is_none());
    assert_eq!(
        second.native.unwrap().2 & Tech::CastleAge.bit(),
        Tech::CastleAge.bit()
    );

    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    restored.tick = first.impact;
    restored.advance_projectiles(&mut Vec::new());
    assert_eq!(restored.unit(neighbour).unwrap().hp, hp);
    restored.tick = second.impact;
    restored.advance_projectiles(&mut Vec::new());
    assert!(restored.unit(neighbour).unwrap().hp < hp);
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
fn researched_blast_reaches_a_target_that_moves_out_of_the_direct_impact() {
    let (mut world, shooter) = trebuchet_blast_world(150, -800);
    let target = world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Militia,
            WorldPosition::new(32_000, 32_000),
        )
        .unwrap();
    let hp = world.unit(target).unwrap().hp;
    world.complete_research(PlayerId(0), Tech::CastleAge, &mut Vec::new());
    world.launch_projectile(shooter, target, (20, 0), ProjectileKind::Stone, false);
    let impact = world.projectiles().next().unwrap().impact;
    world.tick = impact;
    let moved = WorldPosition::new(32_700, 32_000);
    let index = world.lookup[&target];
    assert_eq!(
        world.units[index].state.position.tile_floor(),
        moved.tile_floor()
    );
    world.units[index].state.position = moved;
    world.advance_projectiles(&mut Vec::new());

    assert_eq!(world.unit(target).unwrap().hp, hp - 8);
}

#[test]
fn delayed_lethal_shot_finishes_dead_shooters_record() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.set_fog_disabled(true);
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let from = WorldPosition::new(512, 512);
    let shooter = w.spawn_kind(own, crate::UnitKind::Archer, from).unwrap();
    let victim = w
        .spawn_kind(enemy, crate::UnitKind::Villager, from)
        .unwrap();
    w.launch_projectile(shooter, victim, (10_000, 0), ProjectileKind::Melee, false);
    let impact = w.projectiles().next().unwrap().impact;
    w.kill_unit(w.lookup[&shooter]);
    assert_eq!(w.pending_combat_deaths(own, &[shooter]), vec![shooter]);
    assert!(w.pending_combat_deaths(enemy, &[shooter]).is_empty());
    assert!(w.death_combat_records(own, &[shooter]).is_empty());
    w.tick = impact;
    w.advance_projectiles(&mut vec![]);
    assert_eq!(w.unit(victim).unwrap().hp, 0);
    assert!(!w.has_live_combat_record(shooter, own));
    let summary = w.death_combat_records(own, &[shooter]);
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].1.kills, 1);
    assert!(w.death_combat_records(enemy, &[shooter]).is_empty());
}

#[test]
fn pending_projectile_credit_does_not_reveal_a_death_in_fog() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let from = WorldPosition::new(512, 512);
    let shooter = w.spawn_kind(own, crate::UnitKind::Archer, from).unwrap();
    let early = w
        .spawn_kind(enemy, crate::UnitKind::Villager, from)
        .unwrap();
    let late = w
        .spawn_kind(
            enemy,
            crate::UnitKind::Villager,
            WorldPosition::new(1536, 512),
        )
        .unwrap();
    assert!(w.unit_visible_to(own, early));
    w.launch_projectile(shooter, early, (10_000, 0), ProjectileKind::Melee, false);
    w.launch_projectile(shooter, late, (10_000, 0), ProjectileKind::Melee, false);
    let (first, last) = {
        let mut shots = w.projectiles();
        (shots.next().unwrap().impact, shots.next().unwrap().impact)
    };
    assert!(first < last);
    w.kill_unit(w.lookup[&shooter]);
    assert!(!w.unit_visible_to(own, early));
    w.tick = first;
    w.advance_projectiles(&mut vec![]);
    assert_eq!(w.exact_combat_kills((shooter, own)), 1);
    assert!(w.death_combat_records(own, &[shooter]).is_empty());
    w.tick = last;
    w.advance_projectiles(&mut vec![]);
    assert!(!w.has_live_combat_record(shooter, own));
    assert!(w.death_combat_records(own, &[shooter]).is_empty());
}

#[test]
fn surrender_reclaims_a_dead_shooters_cancelled_attack() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.set_fog_disabled(true);
    let loser = PlayerId(0);
    let winner = PlayerId(1);
    for (seat, x) in [(loser, 8), (winner, 16)] {
        w.insert_building(
            seat,
            crate::BuildingKind::House,
            aoe_core::TileRect::from_xywh(x, 8, 2, 2),
            true,
        )
        .unwrap();
    }
    w.set_diplomacy_ai_seats(&[loser]);
    let from = WorldPosition::new(512, 512);
    let archer = w.spawn_kind(loser, crate::UnitKind::Archer, from).unwrap();
    let casualty = w
        .spawn_kind(winner, crate::UnitKind::Militia, from)
        .unwrap();
    let survivor = w
        .spawn_kind(winner, crate::UnitKind::Militia, from)
        .unwrap();
    w.resolve_hit(
        (archer, loser),
        casualty,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    w.launch_projectile(archer, survivor, (10_000, 0), ProjectileKind::Arrow, false);
    assert_eq!(w.projectiles().count(), 1);
    w.kill_unit(w.lookup[&archer]);
    assert!(w.death_combat_records(loser, &[archer]).is_empty());
    let king = w.spawn_kind(loser, crate::UnitKind::King, from).unwrap();
    w.resolve_hit(
        (survivor, winner),
        king,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    w.advance_surrender(&mut Vec::new());
    assert_eq!(w.surrendered_to(loser), Some(winner));
    assert_eq!(w.projectiles().count(), 0);
    assert!(!w.has_live_combat_record(archer, loser));
    assert_eq!(w.death_combat_records(loser, &[archer])[0].1.kills, 1);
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
    for game in [&mut w, &mut restored] {
        let impact = game.projectiles().next().unwrap().impact;
        game.tick = impact;
        game.advance_projectiles(&mut Vec::new());
        assert!(game.pending_combat_deaths(own, &[shooter]).is_empty());
        assert_eq!(game.death_combat_records(own, &[shooter])[0].1.kills, 2);
    }
}
