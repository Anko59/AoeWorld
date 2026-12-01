use super::steward::{boat_near, bounded, domain};
use super::*;
/// With every shoal gone, villagers farm while the fleet fills the same
/// Food shortage with traps near its Dock.
#[test]
fn food_demand_keeps_fishing_and_farming_after_the_shoals_are_gone() {
    let mut w = coast();
    let shore = site(&w);
    let (town_center, king) = domain(&mut w, shore);
    let footprint = w.building(town_center).unwrap().footprint;
    let mut villagers = 0;
    'ring: for r in 2..8 {
        for dy in -r..=r {
            for dx in -r..=r {
                let tile = TileCoord::new(footprint.min.x + 2 + dx, footprint.min.y + 2 + dy);
                if dx.abs().max(dy.abs()) == r
                    && w.tile_free(tile)
                    && w.spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
                        .is_ok()
                {
                    villagers += 1;
                    if villagers == 12 {
                        break 'ring;
                    }
                }
            }
        }
    }
    let crate::Terrain::Map { generator, .. } = w.terrain() else {
        panic!()
    };
    let fish: Vec<_> = (0..5)
        .flat_map(|y| (0..8).flat_map(move |x| generator.chunk(x, y).unwrap().resources))
        .filter(|n| matches!(n.object, ObjectKind::DeepFish | ObjectKind::ShoreFish))
        .collect();
    let home = footprint.min;
    let mut near: Vec<_> = fish
        .iter()
        .filter(|n| (n.tile.x - home.x).pow(2) + (n.tile.y - home.y).pow(2) < 70 * 70)
        .copied()
        .collect();
    near.sort_by_key(|n| n.id);
    let boats: Vec<_> = near
        .iter()
        .take(12)
        .map(|n| boat_near(&mut w, *n, PlayerId(0)))
        .collect();
    assert_eq!(boats.len(), 12, "need a dozen boats");
    for node in fish {
        let _ = w.deplete_resource(node.id, node.initial_amount);
    }
    let mut searches = 0;
    for _ in 0..20 * 120 {
        w.advance();
        bounded(&w);
        searches += w.steward_work().resource_searches;
    }
    let farms = w
        .player_buildings_of(PlayerId(0), BuildingKind::Farm)
        .count();
    let farmers = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager && u.task == UnitTask::Farming)
        .count();
    eprintln!("fishing: farms {farms} farmers {farmers} searches {searches}");
    assert!(
        farms >= 1 && farmers >= 1,
        "villagers must keep making food"
    );

    // Ships can start seventy tiles from the Town Center. Allow for the Dock
    // build, the crossing to its water and the ordinary trap build time.
    advance(&mut w, 20 * 120);
    let held = boats
        .iter()
        .filter(|b| w.steward_controller(**b) == Some(king))
        .count();
    assert_eq!(held, boats.len(), "the Steward keeps the fleet employed");
    let traps = w
        .player_buildings_of(PlayerId(0), BuildingKind::FishTrap)
        .filter(|b| b.is_complete())
        .count();
    assert_eq!(traps, boats.len(), "each ship has a working trap");
}
