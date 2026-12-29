//! The Naval Warfare Overhaul (DE update 169123): ship lines, Dock and
//! University technologies, and the single-class combat rules. Sources and
//! stated assumptions: docs/navy.md.
use super::*;
use crate::{Age, BuildingKind, Stockpile, Tech};

struct Fleet {
    world: GameWorld,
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
    world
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
    Fleet { world, water }
}

fn finish(world: &mut GameWorld, tech: Tech) {
    world.complete_research(PlayerId(0), tech, &mut Vec::new());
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
