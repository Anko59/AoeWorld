use super::*;
use crate::civilisation::{BuildingBaseline, CivilisationRules, ImportedBuilding};
use crate::{Age, Stockpile};
use aoe_core::{Seed, WorldConfig};

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap()
}

fn place(w: &mut GameWorld, owner: PlayerId, kind: BuildingKind, x: i32) -> EntityId {
    let rules = kind.rules();
    let rect = TileRect::from_xywh(x, 32, rules.side, rules.depth);
    w.insert_building(owner, kind, rect, true).unwrap()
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
