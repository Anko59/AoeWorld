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

#[test]
fn local_depots_and_every_fallback_match_the_full_order() {
    let mut w = world();
    let player = PlayerId(0);
    let kind = ResourceKind::Food;
    let mill = BuildingKind::Mill;
    let left = place(&mut w, player, mill, 24);
    let x = w.building(left).unwrap().footprint.max.x;
    let right = place(&mut w, player, mill, x + 11);
    for i in 0..32 {
        w.insert_building(
            player,
            mill,
            TileRect::from_xywh(4 + i % 8 * 10, 50 + i / 8 * 10, 3, 3),
            true,
        )
        .unwrap();
    }
    let tie = TileCoord::new(x + 5, 32);
    let dock = place(&mut w, player, BuildingKind::Dock, x + 4);
    let pending = w
        .insert_building(player, mill, TileRect::from_xywh(10, 44, 3, 3), false)
        .unwrap();
    let check = |w: &GameWorld, from| {
        for (docks, scope) in [(true, Scope::All), (false, Scope::NoDocks)] {
            let expected = w.ordered_dropoffs(player, from, kind, scope);
            let actual = w
                .land_dropoffs(player, from, kind, docks)
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{from:?}, docks {docks}");
        }
    };
    let sites = w.dropoff_sites(player, kind).unwrap();
    assert_eq!(w.nearby_land_dropoff(sites, tie), Some(left));
    assert_eq!(
        w.land_dropoffs(player, tie, kind, false)
            .take(2)
            .collect::<Vec<_>>(),
        [left, right]
    );
    assert_eq!(w.land_dropoffs(player, tie, kind, true).next(), Some(dock));
    for y in (0..96).step_by(5) {
        for x in (0..96).step_by(3) {
            check(&w, TileCoord::new(x, y));
        }
    }
    w.economy.buildings.get_mut(&pending).unwrap().state = crate::ConstructionState::Complete;
    let near = TileCoord::new(10, 47);
    check(&w, near);
    assert_eq!(
        w.land_dropoffs(player, near, kind, false).next(),
        Some(pending)
    );
    w.remove_building(left);
    check(&w, tie);
}
