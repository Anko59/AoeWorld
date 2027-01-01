use super::*;
use crate::{BuildingKind, CarriedResource, UnitKind};
mod controls;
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
        // Not the last seat: razing that would hand the kingdom over.
        world
            .insert_building(
                PlayerId(0),
                BuildingKind::TownCenter,
                TileRect::from_xywh(160, 160, 4, 4),
                true,
            )
            .unwrap();
        // A realm needs a building of its own to order a seat razed.
        world
            .insert_building(
                PlayerId(1),
                BuildingKind::House,
                TileRect::from_xywh(140, 140, 2, 2),
                true,
            )
            .unwrap();
        let enemy = world.spawn_militia(PlayerId(1), at(104, 100)).unwrap();
        world.issue_raze(PlayerId(1), building, true).unwrap();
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

#[test]
fn a_garrisoned_archer_uses_its_seat_attack_in_the_tower() {
    use crate::{
        Tech,
        civilisation::{CivilisationRules, NativeStatChange, NativeUnitEffect, NativeUnitStat},
    };
    let mut world = world();
    let owner = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    rules.set_stock_unit_effects(
        UnitKind::Archer,
        vec![NativeUnitEffect {
            tech: Tech::Fletching,
            stat: NativeUnitStat::Attack(3),
            change: NativeStatChange::Add(3000),
        }],
    );
    world.set_civilisation_rules(owner, rules).unwrap();
    let tower = world
        .insert_building(
            owner,
            BuildingKind::WatchTower,
            TileRect::from_xywh(100, 100, 1, 1),
            true,
        )
        .unwrap();
    enter(&mut world, tower, UnitKind::Archer);
    let before = world.building_arrow_count(tower);
    world.complete_research(owner, Tech::Fletching, &mut Vec::new());
    assert!(world.building_arrow_count(tower) > before + 1);
}

#[test]
fn archer_only_research_does_not_raise_villager_firepower() {
    use crate::{
        Tech,
        civilisation::{CivilisationRules, NativeStatChange, NativeUnitEffect, NativeUnitStat},
    };
    let mut world = world();
    let owner = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    rules.set_building_durability(
        BuildingKind::WatchTower,
        vec![NativeUnitEffect {
            tech: Tech::Masonry,
            stat: NativeUnitStat::HitPoints,
            change: NativeStatChange::Add(100),
        }],
    );
    world.set_civilisation_rules(owner, rules).unwrap();
    let tower = world
        .insert_building(
            owner,
            BuildingKind::WatchTower,
            TileRect::from_xywh(100, 100, 1, 1),
            true,
        )
        .unwrap();
    for _ in 0..3 {
        enter(&mut world, tower, UnitKind::Villager);
    }
    let before = world.building_arrow_count(tower);
    for tech in [Tech::Fletching, Tech::BodkinArrow, Tech::Bracer] {
        world.complete_research(owner, tech, &mut Vec::new());
    }
    assert_eq!(world.building_arrow_count(tower), before);
}

#[test]
fn ballistics_leads_a_moving_target_from_a_garrisoned_town_center() {
    fn aim(researched: bool) -> i32 {
        let (mut w, center) = shelter(BuildingKind::TownCenter);
        if researched {
            w.complete_research(PlayerId(0), crate::Tech::Ballistics, &mut Vec::new());
        }
        let target = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(106, 100))
            .unwrap();
        w.issue_move(target, at(106, 110)).unwrap();
        advance(&mut w, 2);
        enter(&mut w, center, UnitKind::Villager);
        w.projectiles()
            .find(|p| p.attacker == center && p.target == target)
            .unwrap()
            .to
            .y
    }
    assert!(aim(true) > aim(false));
}

#[test]
fn guard_tower_villagers_share_bow_research_but_not_tower_attack() {
    let (mut world, tower) = shelter(BuildingKind::GuardTower);
    enter(&mut world, tower, UnitKind::Villager);
    assert_eq!(world.building_arrow_count(tower), 1);
    for _ in 0..3 {
        enter(&mut world, tower, UnitKind::Villager);
    }
    assert_eq!(world.building_arrow_count(tower), 3);
    world.complete_research(PlayerId(0), crate::Tech::Fletching, &mut Vec::new());
    assert_eq!(world.building_arrow_count(tower), 4);
    world.complete_research(PlayerId(0), crate::Tech::Arrowslits, &mut Vec::new());
    assert_eq!(world.building_arrow_count(tower), 3);
}
