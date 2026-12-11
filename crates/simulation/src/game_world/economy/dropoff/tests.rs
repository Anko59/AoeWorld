use super::*;
use crate::civilisation::{BuildingBaseline, CivilisationRules, ImportedBuilding};
use crate::{Age, Stockpile};
use aoe_core::{Seed, WorldConfig, WorldPosition};

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap()
}

fn place(w: &mut GameWorld, owner: PlayerId, kind: BuildingKind, x: i32) -> EntityId {
    let rules = kind.rules();
    let rect = TileRect::from_xywh(x, 32, rules.side, rules.depth);
    w.insert_building(owner, kind, rect, true).unwrap()
}

#[test]
fn ring_ties_use_id_across_buckets_and_ship_order_skips_land_buildings() {
    let mut w = world();
    let p = PlayerId(0);
    let from = TileCoord::new(32, 32);
    let food = ResourceKind::Food;
    assert_eq!(w.nearest_dropoff(p, from, food), None);
    // Both nearest rings are four tiles away. The Dock has the lower ID.
    let dock = place(&mut w, p, BuildingKind::Dock, 25);
    let mill = place(&mut w, p, BuildingKind::Mill, 37);
    let town = place(&mut w, p, BuildingKind::TownCenter, 50);
    let other = place(&mut w, PlayerId(1), BuildingKind::Mill, 32);
    assert_eq!(w.dropoff_order(p, from, food), [dock, mill, town]);
    let second = place(&mut w, p, BuildingKind::Dock, 41);
    assert_eq!(w.dropoff_order(p, from, food), [dock, mill, second, town]);
    assert_eq!(w.trip_dock_order(p, from, food), [dock, second]);
    assert_eq!(w.nearest_dropoff(p, from, food), Some(dock));
    assert_eq!(w.nearest_land_dropoff(p, from, food, false), Some(mill));
    assert_eq!(w.nearest_land_dropoff(p, from, food, true), Some(dock));
    assert_eq!(w.nearest_dropoff(PlayerId(1), from, food), Some(other));
    assert_eq!(w.dropoff_order(p, from, ResourceKind::Stone), [town]);
    w.remove_building(dock);
    assert_eq!(w.nearest_dropoff(p, from, food), Some(mill));
    assert_eq!(w.trip_dock_order(p, from, food), [second]);
}

#[test]
fn warm_index_tracks_projected_foundation_until_completion() {
    let mut w = world();
    w.set_fog_disabled(true);
    let p = PlayerId(0);
    let from = TileCoord::new(29, 32);
    let wood = ResourceKind::Wood;
    let town = place(&mut w, p, BuildingKind::TownCenter, 60);
    let camp = w
        .insert_building(
            p,
            BuildingKind::LumberCamp,
            TileRect::from_xywh(30, 32, 2, 2),
            false,
        )
        .unwrap();
    assert_eq!(w.dropoff_order(p, from, wood), [town]);
    let builder = w
        .spawn_villager(p, WorldPosition::from_tile_center(from).unwrap())
        .unwrap();
    w.issue_construct(p, &[builder], camp).unwrap();
    for _ in 0..900 {
        w.advance();
        let complete = w.building(camp).unwrap().is_complete();
        let expected = if complete { camp } else { town };
        assert_eq!(w.nearest_dropoff(p, from, wood), Some(expected));
        if complete {
            assert_eq!(w.dropoff_order(p, from, wood), [camp, town]);
            assert!(w.dropoff_sites(p, wood).unwrap().unfinished.is_empty());
            return;
        }
    }
    panic!("worker did not finish the camp");
}

fn storehouse_rules(slot: BuildingKind, resource: ResourceKind) -> CivilisationRules {
    let mut rules = CivilisationRules::new(1);
    let mut accepts = [false; 4];
    accepts[resource as usize] = true;
    rules.add_imported_building(
        slot,
        ImportedBuilding {
            native_id: 3200,
            name: "Storehouse".into(),
            age: Age::Dark,
            baseline: BuildingBaseline {
                cost: Stockpile::default(),
                seconds: 1,
                hp: 100,
                los: 4,
                footprint: [2, 2],
                melee_armour: 0,
                pierce_armour: 0,
                attack: None,
            },
            required: None,
            population_support: 0,
            garrison: 0,
            accepts,
            shoreline: false,
            projectile: None,
        },
    );
    rules
}

#[test]
fn conquest_reindexes_imported_dropoffs_by_the_receiving_seats_rules() {
    let mut w = world();
    let (a, b) = (PlayerId(0), PlayerId(1));
    let (wood, gold) = (ResourceKind::Wood, ResourceKind::Gold);
    let slot = BuildingKind::from_imported_slot(0).unwrap();
    w.set_civilisation_rules(a, storehouse_rules(slot, wood))
        .unwrap();
    w.set_civilisation_rules(b, storehouse_rules(slot, gold))
        .unwrap();
    let store = place(&mut w, a, slot, 30);
    let town = place(&mut w, b, BuildingKind::TownCenter, 60);
    let from = TileCoord::new(29, 32);
    assert_eq!(w.dropoff_order(a, from, wood), [store]);
    assert!(w.dropoff_order(a, from, gold).is_empty());
    assert_eq!(w.dropoff_order(b, from, gold), [town]);
    assert_eq!(w.dropoff_order(b, from, wood), [town]);
    w.transfer_conquered_buildings(a, b);
    assert!(w.dropoff_order(a, from, wood).is_empty());
    assert_eq!(w.dropoff_order(b, from, gold), [store, town]);
    assert_eq!(w.dropoff_order(b, from, wood), [town]);
}
