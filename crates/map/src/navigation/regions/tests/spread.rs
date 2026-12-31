//! One search from a destination prices many walks to it.
use super::*;
use crate::navigation::regions::Spread;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const TO: TileCoord = TileCoord::new(170, 90);

/// Three walls with one gap each, on alternating sides.
fn maze() -> Grid {
    let mut grid = Grid::new(192, 192);
    for (x, gap) in [(50, 20), (90, 160), (130, 30)] {
        for y in (0..192).filter(|y| !(gap..gap + 6).contains(y)) {
            grid.set(TileCoord::new(x, y), RegionTile::Blocked);
        }
    }
    grid
}

/// The shortest tile walk, in the units a march is priced in.
fn shortest(grid: &Grid, from: TileCoord, to: TileCoord) -> u64 {
    let mut best = BTreeMap::from([(from, 0_u64)]);
    let mut open = BinaryHeap::from([Reverse((0_u64, from))]);
    let free = |tile| grid.get(tile) == RegionTile::Open;
    while let Some(Reverse((cost, at))) = open.pop() {
        if at == to {
            return cost;
        }
        for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            let next = TileCoord::new(at.x + dx, at.y + dy);
            let corners =
                free(TileCoord::new(at.x + dx, at.y)) && free(TileCoord::new(at.x, at.y + dy));
            let step = cost + if dx != 0 && dy != 0 { 1_448 } else { 1_024 };
            if free(next) && corners && best.get(&next).is_none_or(|&known| step < known) {
                best.insert(next, step);
                open.push(Reverse((step, next)));
            }
        }
    }
    panic!("no walk from {from:?}")
}

fn spread(player: u32, to: TileCoord) -> Spread {
    let around = (TileCoord::new(0, 0), TileCoord::new(40, 180));
    Spread::new(player, to, around)
}

#[test]
fn shared_walks_cost_what_lone_walks_cost_and_are_near_the_shortest() {
    let grid = maze();
    let mut regions = Regions::new(192, 192, LandBucket::Small);
    let mut shared = spread(0, TO);
    for y in (5..190).step_by(17) {
        let from = TileCoord::new(5 + y % 30, y);
        let lone = regions.march(&grid, &mut spread(0, TO), &[from]);
        let together = regions.march(&grid, &mut shared, &[from]);
        assert_eq!(lone, together, "{from:?}");
        let (at, march) = together.unwrap();
        assert_eq!((at, march.points.first()), (0, Some(&from)));
        assert_eq!(march.points.last(), Some(&TO));
        let exact = shortest(&grid, from, TO);
        assert!(
            march.cost >= exact && march.cost <= exact * 6 / 5,
            "{from:?}: {} against {exact}",
            march.cost
        );
    }
}

#[test]
fn a_shared_search_keeps_to_one_way_steps() {
    let mut grid = Grid::new(128, 128);
    let row = |x, y| TileCoord::new(x, y);
    // Nothing climbs north over the line, and nothing blocks going south.
    for x in 0..128 {
        for dx in -1..=1 {
            grid.walls.insert((row(x, 64), row(x + dx, 63)));
        }
    }
    let mut regions = Regions::new(128, 128, LandBucket::Small);
    let (north, south) = (row(20, 10), row(100, 110));
    let down = regions.march(&grid, &mut spread(0, south), &[north]);
    assert!(down.is_some());
    let up = regions.march(&grid, &mut spread(0, north), &[south]);
    assert_eq!(up, None);
}

#[test]
fn a_shared_search_keeps_to_each_players_gates() {
    let mut grid = Grid::new(128, 128);
    for y in 0..128 {
        let class = if (60..64).contains(&y) {
            RegionTile::Gate(1)
        } else {
            RegionTile::Blocked
        };
        grid.set(TileCoord::new(64, y), class);
    }
    grid.owners.insert(1, 3);
    let mut regions = Regions::new(128, 128, LandBucket::Small);
    let (from, to) = (TileCoord::new(10, 10), TileCoord::new(110, 100));
    assert!(regions.march(&grid, &mut spread(3, to), &[from]).is_some());
    assert_eq!(regions.march(&grid, &mut spread(2, to), &[from]), None);
}

#[test]
fn the_first_tile_with_a_way_is_taken() {
    let mut grid = maze();
    let sealed = TileCoord::new(10, 10);
    for x in 8..=12 {
        for y in 8..=12 {
            if x == 8 || x == 12 || y == 8 || y == 12 {
                grid.set(TileCoord::new(x, y), RegionTile::Blocked);
            }
        }
    }
    let mut regions = Regions::new(192, 192, LandBucket::Small);
    let open = TileCoord::new(20, 40);
    let found = regions.march(&grid, &mut spread(0, TO), &[sealed, open]);
    assert_eq!(found.unwrap().0, 1);
    let both = [open, TileCoord::new(20, 140)];
    let found = regions.march(&grid, &mut spread(0, TO), &both);
    assert_eq!(found.unwrap().0, 0);
}
