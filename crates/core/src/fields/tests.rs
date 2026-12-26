use super::*;

const FARM: [i32; 2] = [5, 5];

fn meets(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

/// Lays farms one after the other, each on the first place still free.
fn laid(depot: TileRect, count: usize) -> Vec<TileRect> {
    let places = field_places(depot, FARM);
    let mut farms: Vec<TileRect> = Vec::new();
    for _ in 0..count {
        let free = places.iter().find_map(|at| {
            let farm = TileRect::from_xywh(at.x, at.y, FARM[0], FARM[1]);
            let clear = !meets(farm, depot) && farms.iter().all(|other| !meets(farm, *other));
            clear.then_some(farm)
        });
        farms.extend(free);
    }
    farms
}

#[test]
fn eight_farms_ring_a_town_center_and_a_mill_and_all_deliver_there() {
    for side in [2, 4] {
        let depot = TileRect::from_xywh(100, 100, side, side);
        let ring: Vec<_> = (0..RING)
            .filter_map(|slot| field_slot(depot, FARM, slot))
            .collect();
        assert_eq!(ring.len(), 8, "side {side}");
        let farms = laid(depot, 8);
        assert_eq!(farms.len(), 8);
        for farm in farms {
            assert!(ring.contains(&farm.min), "side {side}: {farm:?}");
            assert!(field_distance(depot, FARM, farm.min).is_some());
        }
    }
}

#[test]
fn the_nearest_places_come_first_and_the_gaps_after_the_ring() {
    let depot = TileRect::from_xywh(50, 60, 4, 4);
    let places = field_places(depot, FARM);
    let ways: Vec<_> = places
        .iter()
        .map(|at| field_distance(depot, FARM, *at).unwrap())
        .collect();
    assert!(ways[..8].is_sorted());
    assert!(ways[8..].is_sorted());
    assert!(ways.iter().all(|way| *way <= FIELD_DELIVERY_SQUARED));
    // A wall of trees over the ring still leaves the gaps to choose from.
    assert!(places.len() > 100);
}
