//! The Naval Warfare Overhaul (DE update 169123): ship lines, Dock and
//! University technologies, and the single-class combat rules. Sources and
//! stated assumptions: docs/navy.md.
use super::*;
use crate::{Age, BuildingKind, Stockpile, Tech};

mod production;
mod volleys;

struct Fleet {
    world: GameWorld,
    dock: EntityId,
    water: TileCoord,
}

fn grant(world: &mut GameWorld, age: Age) {
    let player = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    player.stockpile = Stockpile {
        food: 100_000,
        wood: 100_000,
        gold: 100_000,
        stone: 0,
    };
    player.population_cap = 500;
    player.age = age;
    player.researched |= Tech::FeudalAge.bit();
    if age >= Age::Castle {
        player.researched |= Tech::CastleAge.bit();
    }
    if age >= Age::Imperial {
        player.researched |= Tech::ImperialAge.bit();
    }
}

fn fleet(age: Age) -> Fleet {
    let mut world = coast();
    world
        .place_town_center(PlayerId(0), TileCoord::new(10, 10))
        .unwrap();
    let (land, water) = bank(&world);
    let dock = world
        .insert_building(
            PlayerId(0),
            BuildingKind::Dock,
            TileRect::from_xywh(land.x - 1, land.y + 4, 3, 3),
            true,
        )
        .unwrap();
    world
        .insert_building(
            PlayerId(0),
            BuildingKind::University,
            TileRect::from_xywh(land.x - 8, land.y + 20, 4, 4),
            true,
        )
        .unwrap();
    grant(&mut world, age);
    Fleet { world, dock, water }
}

fn finish(world: &mut GameWorld, tech: Tech) {
    world.complete_research(PlayerId(0), tech, &mut Vec::new());
}

#[test]
fn the_dock_trains_each_ship_line_in_its_age() {
    use UnitKind::*;
    let mut f = fleet(Age::Feudal);
    for kind in [Galley, FireGalley, DemolitionRaft, Hulk] {
        assert_eq!(
            f.world.issue_train(PlayerId(0), f.dock, kind),
            Ok(()),
            "{kind:?}"
        );
        f.world
            .cancel_production_head_for_test(PlayerId(0), f.dock)
            .unwrap();
    }
    // Second tier needs Castle Age and Medium Warships; training a base ship
    // after the upgrade queues the upgraded one.
    assert_eq!(
        f.world.issue_train(PlayerId(0), f.dock, WarGalley),
        Err(EconomyError::RequiresCastleAge)
    );
    assert_eq!(
        f.world.issue_train(PlayerId(0), f.dock, CannonGalleon),
        Err(EconomyError::RequiresImperialAge)
    );
    grant(&mut f.world, Age::Castle);
    assert_eq!(
        f.world.issue_train(PlayerId(0), f.dock, FireShip),
        Err(EconomyError::TechRequirementMissing)
    );
    finish(&mut f.world, Tech::WarGalley);
    for (queued, trained) in [(Galley, WarGalley), (FireGalley, FireShip), (Hulk, WarHulk)] {
        f.world.issue_train(PlayerId(0), f.dock, queued).unwrap();
        let queue = &f.world.building(f.dock).unwrap().production_queue;
        assert_eq!(queue.back().unwrap().kind.unit(), Some(trained));
        f.world
            .cancel_production_head_for_test(PlayerId(0), f.dock)
            .unwrap();
    }
    assert_eq!(
        f.world.issue_train(PlayerId(0), f.dock, Galleon),
        Err(EconomyError::RequiresImperialAge)
    );
    grant(&mut f.world, Age::Imperial);
    assert_eq!(
        f.world.issue_train(PlayerId(0), f.dock, Galleon),
        Err(EconomyError::TechRequirementMissing)
    );
    finish(&mut f.world, Tech::HeavyWarships);
    for (queued, trained) in [
        (Galley, Galleon),
        (WarGalley, Galleon),
        (FireGalley, FastFireShip),
        (Hulk, Carrack),
    ] {
        f.world.issue_train(PlayerId(0), f.dock, queued).unwrap();
        let queue = &f.world.building(f.dock).unwrap().production_queue;
        assert_eq!(queue.back().unwrap().kind.unit(), Some(trained));
        f.world
            .cancel_production_head_for_test(PlayerId(0), f.dock)
            .unwrap();
    }
    // Cannon Galleon needs no Chemistry after the overhaul; Catapult Galleon
    // is the same slot for civilisations without it.
    for kind in [CannonGalleon, CatapultGalleon] {
        assert_eq!(
            f.world.issue_train(PlayerId(0), f.dock, kind),
            Ok(()),
            "{kind:?}"
        );
        f.world
            .cancel_production_head_for_test(PlayerId(0), f.dock)
            .unwrap();
    }
    assert_eq!(
        f.world.issue_train(PlayerId(0), f.dock, EliteCannonGalleon),
        Err(EconomyError::TechRequirementMissing)
    );
}

#[test]
fn the_demolition_line_upgrades_one_step_per_tech_and_cannons_go_elite() {
    use UnitKind::*;
    let mut f = fleet(Age::Imperial);
    let raft = ship(&mut f.world, DemolitionRaft, f.water, 0);
    let cannon = ship(
        &mut f.world,
        CannonGalleon,
        TileCoord::new(f.water.x + 4, f.water.y),
        0,
    );
    finish(&mut f.world, Tech::DemolitionShip);
    assert_eq!(f.world.unit(raft).unwrap().kind, DemolitionShip);
    finish(&mut f.world, Tech::HeavyDemolitionShip);
    assert_eq!(f.world.unit(raft).unwrap().kind, HeavyDemolitionShip);
    assert_eq!(f.world.unit(cannon).unwrap().kind, CannonGalleon);
    finish(&mut f.world, Tech::EliteCannonGalleon);
    assert_eq!(f.world.unit(cannon).unwrap().kind, EliteCannonGalleon);
}

#[test]
fn fire_ship_melee_damage_is_resisted_by_the_hulk_line() {
    use UnitKind::*;
    assert_eq!(
        crate::unit_combat(FireShip).attack_kind,
        crate::DamageKind::Melee
    );
    let burn = |victim| {
        let mut w = coast();
        let (_, water) = bank(&w);
        let attacker = ship(&mut w, FireShip, water, 0);
        let target = ship(&mut w, victim, TileCoord::new(water.x + 1, water.y), 1);
        w.issue_stance(PlayerId(1), &[target], aoe_core::CombatStance::NoAttack)
            .unwrap();
        let before = w.unit(target).unwrap().hp;
        w.issue_attack(PlayerId(0), attacker, target).unwrap();
        advance(&mut w, 40);
        before - w.unit(target).unwrap().hp
    };
    let galley = burn(Galley);
    let hulk = burn(Hulk);
    assert!(galley > 0 && hulk > 0, "fire hurts both: {galley}, {hulk}");
    assert!(
        hulk * 2 < galley,
        "the Hulk's melee armour resists fire: {hulk} vs {galley}"
    );
}

#[test]
fn a_cannon_galleon_throws_splash_shot_and_has_a_minimum_range() {
    use UnitKind::*;
    let mut w = coast();
    let (_, water) = bank(&w);
    let cannon = ship(&mut w, CannonGalleon, water, 0);
    let at_impact = at(TileCoord::new(water.x + 8, water.y));
    let a = w.spawn_kind(PlayerId(1), Galley, at_impact).unwrap();
    let near = WorldPosition::new(
        at_impact.x,
        at_impact.y + aoe_core::FIXED_SUBUNITS_PER_TILE / 8,
    );
    let b = w.spawn_kind(PlayerId(1), Galley, near).unwrap();
    let outside = ship(&mut w, Galley, TileCoord::new(water.x + 8, water.y + 1), 1);
    for id in [a, b, outside] {
        w.issue_stance(PlayerId(1), &[id], aoe_core::CombatStance::NoAttack)
            .unwrap();
    }
    for id in [a, b] {
        w.units[w.lookup[&id]].state.hp = 1;
    }
    w.start_match_statistics(None);
    w.issue_attack(PlayerId(0), cannon, a).unwrap();
    let mut stone = false;
    let (hp_a, hp_b) = (w.unit(a).unwrap().hp, w.unit(b).unwrap().hp);
    let hp_outside = w.unit(outside).unwrap().hp;
    for _ in 0..400 {
        advance(&mut w, 1);
        stone |= w
            .projectiles()
            .any(|p| p.kind == crate::ProjectileKind::Stone);
        if w.unit(a).unwrap().hp == 0 {
            break;
        }
    }
    assert!(stone, "cannon shot is a thrown stone");
    assert!(w.unit(a).unwrap().hp < hp_a, "target hit");
    assert!(
        w.unit(b).unwrap().hp < hp_b,
        "splash hits a ship inside the quarter-tile blast"
    );
    assert_eq!(w.unit(outside).unwrap().hp, hp_outside);
    let stats = w.take_match_statistics();
    assert_eq!((stats.realms[0].kills, stats.realms[1].losses), (2, 2));
    // Inside the three-tile minimum range nothing is fired.
    let mut w = coast();
    let (_, water) = bank(&w);
    let cannon = ship(&mut w, CannonGalleon, water, 0);
    let close = ship(&mut w, FishingShip, TileCoord::new(water.x + 1, water.y), 1);
    let hp = w.unit(close).unwrap().hp;
    w.issue_attack(PlayerId(0), cannon, close).unwrap();
    advance(&mut w, 400);
    assert_eq!(w.unit(close).unwrap().hp, hp);
}

#[test]
fn incendiaries_make_a_sunk_fire_ship_blast_nearby_enemies() {
    use UnitKind::*;
    let sink = |incendiaries: bool| {
        let mut w = coast();
        w.place_town_center(PlayerId(0), TileCoord::new(10, 10))
            .unwrap();
        let (_, water) = bank(&w);
        w.economy.players.get_mut(&PlayerId(0)).unwrap().researched |= if incendiaries {
            Tech::Incendiaries.bit()
        } else {
            0
        };
        let fire = ship(&mut w, FireShip, water, 0);
        let neighbour = ship(&mut w, Galley, TileCoord::new(water.x + 1, water.y), 1);
        let hp = w.unit(neighbour).unwrap().hp;
        w.issue_stance(PlayerId(1), &[neighbour], aoe_core::CombatStance::NoAttack)
            .unwrap();
        let index = w.lookup[&fire];
        w.units[index].state.hp = 1;
        let mut changed = Vec::new();
        w.resolve_hit(
            (neighbour, PlayerId(1)),
            fire,
            50,
            0,
            crate::DamageKind::Pierce,
            &mut changed,
        );
        assert!(w.unit(fire).is_none_or(|u| u.hp == 0));
        advance(&mut w, 1);
        hp - w.unit(neighbour).unwrap().hp
    };
    assert_eq!(sink(false), 0);
    assert!(sink(true) > 0);
}

#[test]
fn transport_seats_follow_the_catalogue_through_both_armour_technologies() {
    let Fleet {
        mut world, water, ..
    } = fleet(Age::Imperial);
    let player = PlayerId(0);
    let land = bank(&world).0;
    let boat = ship(&mut world, UnitKind::TransportShip, water, 0);
    let kind = UnitKind::TransportShip;
    let base = world.researched_unit_combat(player, kind, true, 0);
    for (mask, gain) in [
        (Tech::Careening.bit(), 1),
        (Tech::Careening.bit() | Tech::DryDock.bit(), 2),
    ] {
        let stats = world.researched_unit_combat(player, kind, true, mask);
        assert_eq!(stats.pierce_armour, base.pierce_armour + gain);
        assert_eq!(stats.speed_hundredths, base.speed_hundredths);
        assert_eq!(
            world.researched_speed(Some(player), kind, true, mask),
            base.speed_hundredths
        );
    }
    let people: Vec<_> = (0..21)
        .map(|_| world.spawn_militia(player, at(land)).unwrap())
        .collect();
    assert_eq!(world.transport_capacity(player), 20);
    world.issue_load(player, &people[..6], boat).unwrap();
    finish(&mut world, Tech::Careening);
    assert_eq!(world.transport_capacity(player), 20);
    world.issue_load(player, &people[6..10], boat).unwrap();
    finish(&mut world, Tech::DryDock);
    assert_eq!(world.transport_capacity(player), 20);
    world.issue_load(player, &people[10..20], boat).unwrap();
    assert_eq!(
        world.issue_load(player, &people[20..], boat),
        Err(EconomyError::Capacity)
    );
    assert_eq!(world.transport_cargo(boat), &people[..20]);
    world.issue_unload(player, boat, land).unwrap();
    assert!(world.transport_cargo(boat).is_empty());
    assert!(people.iter().all(|id| world.unit_visible_to(player, *id)));
}
