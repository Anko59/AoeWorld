use super::*;
use crate::{GroundMaterial, WaterKind};
use std::collections::BTreeSet;
use window::Surface;

#[test]
fn province_drainage_keeps_sized_basins_on_opposite_sides_of_a_ridge() {
    let width: i32 = 256;
    let height: i32 = 128;
    let origin = TileCoord::new(0, 0);
    let surfaces = (0..width * height)
        .map(|index| {
            let x = index % width;
            Surface {
                water: WaterKind::None,
                height: 30_000 - (x - 128).abs() * 200,
                material: GroundMaterial::Dirt,
                ..Surface::OPEN_WATER
            }
        })
        .collect();
    let window = Window {
        side: width,
        origin,
        width,
        height,
        surfaces,
    };
    let partition = drainage::partition(&window);
    let left = partition.ids[0];
    let right = partition.ids[(width - 1) as usize];
    assert_ne!(left, right);
    for row in partition.ids.chunks_exact(width as usize) {
        assert!(row[..128].iter().all(|&id| id == left));
        assert!(row[128..].iter().all(|&id| id == right));
    }
}

#[test]
fn province_drainage_preserves_islands_and_rejects_diagonal_land_contacts() {
    let side = 96;
    let island = |x, y| (10..40).contains(&x) && (10..40).contains(&y);
    let mainland = |x, y| x >= 40 && y >= 40;
    let mut surfaces = vec![Surface::OPEN_WATER; (side * side) as usize];
    for y in 0..side {
        for x in 0..side {
            if island(x, y) || mainland(x, y) {
                surfaces[(y * side + x) as usize].water = WaterKind::None;
            }
        }
    }
    let window = Window {
        side,
        origin: TileCoord::new(0, 0),
        width: side,
        height: side,
        surfaces,
    };
    let ids = drainage::partition(&window).ids;
    assert_eq!(ids.iter().copied().collect::<BTreeSet<_>>().len(), 3);
    assert_ne!(
        ids[(39 * side + 39) as usize],
        ids[(40 * side + 40) as usize]
    );
    assert_eq!(ids[0], 0);
}

#[test]
fn province_ford_travel_uses_walkable_paths_from_both_seats() {
    // At y=0 each seat is separated from its river bank by a cliff.
    // The path through the other row reaches the ford.
    let land = Surface {
        water: WaterKind::None,
        passable: true,
        material: GroundMaterial::Dirt,
        ..Surface::OPEN_WATER
    };
    let cliff = Surface {
        passable: false,
        ..land
    };
    let ford = Surface {
        water: WaterKind::River,
        material: GroundMaterial::Ford,
        ..land
    };
    let window = Window {
        side: 5,
        origin: TileCoord::new(0, 0),
        width: 5,
        height: 2,
        surfaces: vec![
            land,
            cliff,
            Surface::OPEN_WATER,
            cliff,
            land,
            land,
            land,
            ford,
            land,
            land,
        ],
    };
    let ids = [1, 1, 0, 4, 4, 1, 1, 0, 4, 4];
    let province = |id, x| Province {
        id,
        area: 4,
        centre: TileCoord::new(x, 0),
        seat: TileCoord::new(x, 0),
        harbour: None,
        terrain: [0; MATERIALS],
        resources: [0; 4],
        runs: Vec::new(),
        neighbors: Vec::new(),
    };
    let mut provinces = [province(1, 0), province(4, 4)];
    let steps = paths::distances(&window, &ids, &provinces);
    let links = crossings::local(&window, &ids, &steps);
    crossings::connect(&mut provinces, links).unwrap();
    let crossing = provinces[0].neighbors[0].crossing.unwrap();
    assert_eq!(crossing.kind, CrossingKind::Ford);
    assert_eq!(crossing.from, TileCoord::new(1, 1));
    assert_eq!(crossing.to, TileCoord::new(3, 1));
    assert_eq!(crossing.walking_seconds, 11);
}

#[test]
fn province_banks_remain_neighbors_across_an_uncrossable_river() {
    let dry = Surface {
        water: WaterKind::None,
        passable: true,
        ..Surface::OPEN_WATER
    };
    let deep = Surface {
        water: WaterKind::River,
        ..Surface::OPEN_WATER
    };
    let window = Window {
        side: 5,
        origin: TileCoord::new(0, 0),
        width: 5,
        height: 1,
        surfaces: vec![dry, deep, deep, deep, dry],
    };
    let links = crossings::local(&window, &[1, 0, 0, 0, 5], &[0; 5]);
    assert_eq!(links.len(), 1);
    let contact = &links[&(1, 5)];
    assert!(!contact.direct);
    assert!(contact.route.is_none());
}
