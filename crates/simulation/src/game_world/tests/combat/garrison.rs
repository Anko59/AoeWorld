use super::*;
use crate::{BuildingKind, CarriedResource, UnitKind};
mod controls;
mod timers;
fn shelter(kind: BuildingKind) -> (GameWorld, EntityId) {
    shelter_at(kind, 100)
}

fn shelter_at(kind: BuildingKind, x: i32) -> (GameWorld, EntityId) {
    let mut world = world();
    world.set_fog_disabled(true);
    let side = kind.rules().side;
    let ground = TileRect::from_xywh(x, 100, side, side);
    let building = world
        .insert_building(PlayerId(0), kind, ground, true)
        .unwrap();
    (world, building)
}

fn enter(world: &mut GameWorld, building: EntityId, kind: UnitKind) -> EntityId {
    let door = world.building(building).unwrap().footprint.min;
    let unit = world
        .spawn_kind(PlayerId(0), kind, at(door.x - 1, door.y))
        .unwrap();
    world.issue_garrison(PlayerId(0), unit, building).unwrap();
    world.advance();
    assert!(
        world.unit(unit).is_none(),
        "garrisoned unit leaves map and lookup"
    );
    assert!(
        world
            .query(TileRect::from_xywh(95, 95, 15, 15))
            .0
            .iter()
            .all(|u| u.id != unit)
    );
    unit
}

#[test]
fn garrison_capacity_rules_and_population_are_authoritative() {
    for (kind, capacity) in [
        (BuildingKind::TownCenter, 15),
        (BuildingKind::WatchTower, 5),
        (BuildingKind::Castle, 20),
    ] {
        let (mut world, building) = shelter(kind);
        assert_eq!(kind.garrison_capacity(), capacity);
        assert!(!kind.admits(UnitKind::FishingShip));
        let foreign = world.spawn_villager(PlayerId(1), at(99, 100)).unwrap();
        assert_eq!(
            world.issue_garrison(PlayerId(0), foreign, building),
            Err(EconomyError::NotOwner)
        );
        let scout = world.spawn_unit(PlayerId(0), at(99, 100)).unwrap();
        if kind == BuildingKind::Castle {
            world.issue_garrison(PlayerId(0), scout, building).unwrap();
            world.advance();
        } else {
            assert_eq!(
                world.issue_garrison(PlayerId(0), scout, building),
                Err(EconomyError::WrongUnitKind)
            );
        }
        let occupied = world.building(building).unwrap().garrison.len();
        for i in occupied..usize::from(capacity) {
            enter(
                &mut world,
                building,
                [
                    UnitKind::Villager,
                    UnitKind::Militia,
                    UnitKind::Archer,
                    UnitKind::Skirmisher,
                    UnitKind::Spearman,
                    UnitKind::ManAtArms,
                ][i % 6],
            );
        }
        let extra = world.spawn_villager(PlayerId(0), at(99, 100)).unwrap();
        let before = world.canonical_hash();
        assert_eq!(
            world.issue_garrison(PlayerId(0), extra, building),
            Err(EconomyError::GarrisonFull)
        );
        assert_eq!(world.canonical_hash(), before, "rejected order is atomic");
        assert_eq!(
            world.building(building).unwrap().garrison.len(),
            usize::from(capacity)
        );
        assert_eq!(
            world.player_economy(PlayerId(0)).unwrap().population_used,
            capacity as u32 + if kind == BuildingKind::Castle { 1 } else { 2 }
        );
        assert_eq!(
            world.issue_ungarrison(PlayerId(1), building, None),
            Err(EconomyError::NotOwner)
        );
    }
}

#[test]
fn garrison_walks_to_the_building_cancels_jobs_and_reserves_space() {
    let (mut world, building) = shelter(BuildingKind::WatchTower);
    let unit = world.spawn_villager(PlayerId(0), at(94, 100)).unwrap();
    world.issue_garrison(PlayerId(0), unit, building).unwrap();
    assert!(world.unit(unit).is_some(), "no teleport on command");
    world.issue_stop(PlayerId(0), unit).unwrap();
    advance(&mut world, 200);
    assert!(world.unit(unit).is_some(), "stop cancels entry");
    world.issue_garrison(PlayerId(0), unit, building).unwrap();
    ticks_until(&mut world, 300, |w| w.unit(unit).is_none());
    assert_eq!(world.building(building).unwrap().garrison.len(), 1);
    let target = world.spawn_villager(PlayerId(1), at(110, 100)).unwrap();
    assert_eq!(
        world.issue_attack(PlayerId(1), target, unit),
        Err(EconomyError::InvalidTarget)
    );
}

#[test]
fn garrison_heals_slowly_and_ejection_preserves_identity_inventory_and_population() {
    for (kind, interval) in [
        (BuildingKind::TownCenter, 200),
        (BuildingKind::Castle, 100),
        (BuildingKind::WatchTower, 200),
    ] {
        let (mut world, building) = shelter(kind);
        let unit = world.spawn_villager(PlayerId(0), at(99, 100)).unwrap();
        let index = world.lookup[&unit];
        world.units[index].state.hp = 10;
        world.units[index].state.carried = Some(CarriedResource {
            kind: aoe_map::ResourceKind::Wood,
            amount: 7,
        });
        world.issue_garrison(PlayerId(0), unit, building).unwrap();
        world.issue_garrison(PlayerId(0), unit, building).unwrap();
        world.advance();
        advance(&mut world, interval - 1);
        assert_eq!(world.building(building).unwrap().garrison[0].unit.hp, 10);
        world.advance();
        assert_eq!(world.building(building).unwrap().garrison[0].unit.hp, 11);
        advance(&mut world, interval * 30);
        assert_eq!(world.building(building).unwrap().garrison[0].unit.hp, 25);
        world
            .issue_ungarrison(PlayerId(0), building, Some(unit))
            .unwrap();
        let ejected = world.unit(unit).unwrap();
        assert_eq!((ejected.hp, ejected.max_hp), (25, 25));
        if kind == BuildingKind::TownCenter {
            assert!(ejected.carried.is_none());
            assert_eq!(
                world.player_economy(PlayerId(0)).unwrap().stockpile.wood,
                7,
                "Town Center entry deposits the load exactly once"
            );
        } else {
            assert_eq!(ejected.carried.unwrap().amount, 7);
        }
        assert!(world.tile_passable(ejected.position.tile_floor()));
        assert_eq!(
            world.player_economy(PlayerId(0)).unwrap().population_used,
            1
        );
        assert!(world.building(building).unwrap().garrison.is_empty());
    }
}

#[test]
fn garrison_destruction_ejects_every_occupant_and_replay_is_deterministic() {
    fn run() -> [u8; 32] {
        let (mut world, building) = shelter(BuildingKind::Castle);
        let ids: Vec<_> = [
            UnitKind::Villager,
            UnitKind::Scout,
            UnitKind::Militia,
            UnitKind::Archer,
        ]
        .into_iter()
        .map(|kind| enter(&mut world, building, kind))
        .collect();
        world.building_mut(building).unwrap().hp = 1;
        let enemy = world.spawn_militia(PlayerId(1), at(104, 100)).unwrap();
        world.issue_attack(PlayerId(1), enemy, building).unwrap();
        let mut destruction_changes = Vec::new();
        for _ in 0..100 {
            let changes = world.advance();
            if world.building(building).is_none() {
                destruction_changes = changes;
                break;
            }
        }
        assert!(world.building(building).is_none());
        for id in ids {
            let unit = world
                .unit(id)
                .expect("destruction releases the original unit");
            assert!(world.tile_passable(unit.position.tile_floor()));
            assert!(
                destruction_changes.iter().any(|unit| unit.id == id),
                "released identities must reach simulation tick consumers"
            );
        }
        assert_eq!(
            world.player_economy(PlayerId(0)).unwrap().population_used,
            4
        );
        world.canonical_hash()
    }
    assert_eq!(run(), run());
}

/// Everybody who leaves takes a tile of their own, also from the crowd that
/// already stands round the building; with every tile taken they still come
/// out. A building beside the edge of the map is no exception.
#[test]
fn a_garrison_leaves_through_a_crowd_onto_free_tiles_first() {
    for west in [100, 2] {
        let (mut w, building) = shelter_at(BuildingKind::TownCenter, west);
        let inside: Vec<_> = (0..5)
            .map(|_| enter(&mut w, building, UnitKind::Militia))
            .collect();
        let side = BuildingKind::TownCenter.rules().side;
        let shut = TileRect::from_xywh(west, 100, side, side);
        let east = west + side;
        let free = [TileCoord::new(east + 2, 101), TileCoord::new(east + 1, 103)];
        for y in 96..104 + side {
            for x in (west - 4).max(0)..east + 4 {
                let tile = TileCoord::new(x, y);
                if !shut.contains(tile) && !free.contains(&tile) {
                    w.spawn_kind(PlayerId(0), UnitKind::Militia, at(x, y))
                        .unwrap();
                }
            }
        }
        w.destroy_building(building);
        let stood: Vec<_> = inside
            .iter()
            .map(|&id| w.unit(id).unwrap().position.tile_floor())
            .collect();
        for tile in free {
            assert_eq!(stood.iter().filter(|&&at| at == tile).count(), 1);
        }
        let left = stood.iter().filter(|&&at| shut.contains(at)).count();
        // The others stand where the building was.
        assert_eq!(left, 3, "{stood:?}");
    }
}

#[test]
fn garrison_arrows_use_projectiles_and_castles_and_tcs_count_every_occupant() {
    for (kind, base) in [
        (BuildingKind::TownCenter, 0),
        (BuildingKind::Castle, 5),
        (BuildingKind::WatchTower, 1),
    ] {
        let (mut world, building) = shelter(kind);
        let target = world.spawn_militia(PlayerId(1), at(106, 101)).unwrap();
        // Hold the damage target still while measuring garrison firepower.
        world
            .issue_stance(PlayerId(1), &[target], aoe_core::CombatStance::NoAttack)
            .unwrap();
        world.advance();
        assert_eq!(
            world
                .projectiles()
                .filter(|p| p.attacker == building)
                .count(),
            base
        );
        advance(&mut world, 40);
        enter(&mut world, building, UnitKind::Militia);
        assert_eq!(
            world.building_arrow_count(building),
            base as u8
                + if kind == BuildingKind::TownCenter {
                    2
                } else {
                    u8::from(kind == BuildingKind::Castle)
                }
        );
        enter(&mut world, building, UnitKind::Villager);
        if kind == BuildingKind::Castle {
            enter(&mut world, building, UnitKind::Villager);
            enter(&mut world, building, UnitKind::Villager);
        }
        assert!(world.building_arrow_count(building) > base as u8);
        let count = world.building_arrow_count(building);
        enter(&mut world, building, UnitKind::Archer);
        assert!(world.building_arrow_count(building) >= count);
        if let Some(unit) = world.unit(target) {
            assert!(
                unit.hp < unit.max_hp || base == 0,
                "existing projectile impacts deal damage"
            );
        }
    }
}

#[test]
fn garrison_volley_launches_the_scaled_arrow_count_and_ejection_removes_the_bonus() {
    for (kind, full, empty) in [
        (BuildingKind::TownCenter, 11, 0),
        (BuildingKind::WatchTower, 5, 1),
        (BuildingKind::Castle, 21, 5),
    ] {
        let (mut world, building) = shelter(kind);
        for _ in 0..kind.garrison_capacity() {
            enter(&mut world, building, UnitKind::Villager);
        }
        world.spawn_militia(PlayerId(1), at(106, 101)).unwrap();
        let before = world.combat.next_projectile;
        world.advance();
        assert_eq!(world.combat.next_projectile - before, full);
        world.issue_ungarrison(PlayerId(0), building, None).unwrap();
        advance(&mut world, 40);
        world.spawn_militia(PlayerId(1), at(106, 101)).unwrap();
        let before = world.combat.next_projectile;
        advance(&mut world, 40);
        assert_eq!(world.combat.next_projectile - before, empty);
    }
}

#[test]
fn garrison_cycles_cannot_reset_town_center_reload() {
    let (mut world, building) = shelter(BuildingKind::TownCenter);
    world.spawn_militia(PlayerId(1), at(106, 101)).unwrap();
    let unit = enter(&mut world, building, UnitKind::Villager);
    let launched = world.combat.next_projectile;
    assert_eq!(launched, 2);
    world.issue_ungarrison(PlayerId(0), building, None).unwrap();
    world.issue_garrison(PlayerId(0), unit, building).unwrap();
    world.advance();
    assert_eq!(world.combat.next_projectile, launched);
    advance(&mut world, 39);
    assert_eq!(world.combat.next_projectile, launched + 2);
}

#[test]
fn garrison_research_upgrades_occupants_and_blocked_exits_never_drop_them() {
    let (mut world, building) = shelter(BuildingKind::TownCenter);
    let villager = enter(&mut world, building, UnitKind::Villager);
    let militia = enter(&mut world, building, UnitKind::Militia);
    world.complete_research(PlayerId(0), crate::Tech::FeudalAge, &mut Vec::new());
    world.complete_research(PlayerId(0), crate::Tech::Loom, &mut Vec::new());
    world.complete_research(PlayerId(0), crate::Tech::ManAtArms, &mut Vec::new());
    let footprint = world.building(building).unwrap().footprint;
    for y in 96..108 {
        for x in 96..108 {
            world.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    world.issue_ungarrison(PlayerId(0), building, None).unwrap();
    assert_eq!(world.building(building).unwrap().garrison.len(), 2);
    for y in 96..108 {
        for x in 96..108 {
            if !footprint.contains(TileCoord::new(x, y)) {
                world.economy.blocked_tiles.remove(&TileCoord::new(x, y));
            }
        }
    }
    world.issue_ungarrison(PlayerId(0), building, None).unwrap();
    assert_eq!(world.unit(villager).unwrap().max_hp, 40);
    assert_eq!(world.unit(militia).unwrap().kind, UnitKind::ManAtArms);
    assert_eq!(world.unit(militia).unwrap().max_hp, 45);
}

/// People who found no room to leave a destroyed building used to be gone
/// after a load.
#[test]
fn after_a_load_people_who_could_not_leave_a_destroyed_building_stand_there() {
    let (mut w, building) = shelter(BuildingKind::WatchTower);
    let inside = [UnitKind::Villager, UnitKind::Archer].map(|kind| enter(&mut w, building, kind));
    let stood = w.economy.buildings.get_mut(&building).unwrap();
    let (ground, waiting) = (stood.footprint, std::mem::take(&mut stood.garrison));
    w.destroy_building(building);
    w.economy.ejections.insert(building, (ground, waiting));
    let mut fresh = world();
    fresh.set_fog_disabled(true);
    let (loaded, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, fresh);
    assert_eq!((report.units, report.units_lost), (2, 0), "{report:?}");
    for id in inside {
        let tile = loaded.unit(id).unwrap().position.tile_floor();
        let near = TileRect::from_xywh(ground.min.x - 1, ground.min.y - 1, 3, 3);
        assert!(near.contains(tile), "{tile:?}");
    }
}
