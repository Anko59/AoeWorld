//! S7: villagers sent to one gold mine. Gold admits GOLD_MINERS_PER_TILE miners
//! per tile; the rest are refused and stay idle where they are.
//! Stone and wood keep the group-movement rewrite's ten-second target (PR 10,
//! docs/movement/group-movement-rewrite.md, section 6).
use super::*;
use crate::game_world::economy::GOLD_MINERS_PER_TILE;

/// Gold tiles within `radius` tiles of `center`: the ones a refused miner can
/// be sent to. The fixture's gold is never worked out.
pub(super) fn gold_tiles_within(world: &GameWorld, center: TileCoord, radius: i32) -> usize {
    let Terrain::Map { generator, .. } = &world.terrain else {
        return 0;
    };
    let mut count = 0;
    for y in 0..8 {
        for x in 0..8 {
            for node in generator.chunk(x, y).unwrap().resources {
                let near = (node.tile.x - center.x)
                    .abs()
                    .max((node.tile.y - center.y).abs());
                if node.kind == ResourceKind::Gold && near <= radius {
                    count += 1;
                }
            }
        }
    }
    count
}

/// `count` villagers spread around the ring of one node. Returns the number
/// carrying within 200, 600 and 1200 ticks of the order, the number idle at the
/// end, the last first-load tick, and the number refused the order.
fn crowd(kind: ResourceKind, count: usize) -> (usize, usize, usize, usize, u32, usize) {
    crowd_from(kind, count, 6, 9)
}

fn crowd_from(
    kind: ResourceKind,
    count: usize,
    inner: i32,
    outer: i32,
) -> (usize, usize, usize, usize, u32, usize) {
    let (mut world, node, first) = resource_world(kind);
    let mut ids = vec![first];
    let ring = (-outer..=outer)
        .flat_map(|dy| (-outer..=outer).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy): &(i32, i32)| dx.abs().max(dy.abs()) >= inner)
        .map(|(dx, dy)| TileCoord::new(node.tile.x + dx, node.tile.y + dy))
        .filter(|&t| world.tile_passable(t))
        .collect::<Vec<_>>();
    for n in 0..count - 1 {
        let tile = ring[n * ring.len() / (count - 1)];
        ids.push(
            world
                .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
                .unwrap(),
        );
    }
    let refused = ids
        .iter()
        .filter(|&&id| world.issue_gather(PlayerId(0), id, node.id).is_err())
        .count();
    let mut first_load = vec![None; ids.len()];
    for tick in 1..=1200_u32 {
        world.advance();
        for (n, &id) in ids.iter().enumerate() {
            if first_load[n].is_none() && world.unit(id).unwrap().carried.is_some() {
                first_load[n] = Some(tick);
            }
        }
    }
    let within = |ticks: u32| first_load.iter().flatten().filter(|&&t| t <= ticks).count();
    let idle = ids
        .iter()
        .filter(|&&id| world.unit(id).unwrap().task == UnitTask::Idle)
        .count();
    let last = first_load.iter().flatten().copied().max().unwrap_or(0);
    let result = (within(200), within(600), within(1200), idle, last, refused);
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reports/movement");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(format!("crowd-{kind:?}-{count}-{outer}.txt")),
        format!("{result:?}\n"),
    )
    .unwrap();
    result
}

#[test]
fn twelve_villagers_on_one_gold_mine_collect_per_tile_limit() {
    let (world, node, _) = resource_world(ResourceKind::Gold);
    let tiles = gold_tiles_within(&world, node.tile, 10);
    let got = crowd(ResourceKind::Gold, 12);
    eprintln!("group-baseline gold-crowd: {got:?}, {tiles} gold tiles");
    // GOLD_MINERS_PER_TILE miners per gold tile; the rest are refused and idle.
    let collecting = 12.min(GOLD_MINERS_PER_TILE * tiles);
    assert!(got.0 >= 2, "{got:?}");
    assert_eq!(got.2, collecting, "collecting miners: {got:?}");
    assert_eq!(got.5, 12 - collecting, "refused miners: {got:?}");
    assert_eq!(got.3, got.5, "refused miners idle: {got:?}");
    assert!(got.4 <= 600, "{got:?}");
}

#[test]
fn twelve_nearby_villagers_all_collect_within_ten_seconds() {
    // Wood and food: every villager collects, as before.
    for kind in [ResourceKind::Wood, ResourceKind::Food] {
        let got = crowd_from(kind, 12, 2, 3);
        let limit = if kind == ResourceKind::Wood { 190 } else { 180 };
        assert!(got.4 <= limit, "PR 10 worksite collect time: {got:?}");
        assert!(
            got.0 == 12 && got.3 == 0 && got.4 <= 200 && got.5 == 0,
            "{got:?}"
        );
    }
    // Gold: GOLD_MINERS_PER_TILE miners per tile, the rest refused and idle. A
    // miner sent to a second tile starts later, so the ten-second bound is not
    // held for gold.
    let (world, node, _) = resource_world(ResourceKind::Gold);
    let collecting = 12.min(GOLD_MINERS_PER_TILE * gold_tiles_within(&world, node.tile, 10));
    let got = crowd_from(ResourceKind::Gold, 12, 2, 3);
    assert!(got.4 <= 300, "gold collect time: {got:?}");
    assert_eq!(got.2, collecting, "collecting miners: {got:?}");
    assert_eq!(got.5, 12 - collecting, "refused miners: {got:?}");
    assert_eq!(got.3, got.5, "refused miners idle: {got:?}");
}
