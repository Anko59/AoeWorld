//! A cramped town behind a forest chokepoint against the same orders on open
//! ground: villager and soldier arrival on identical routes, and how many
//! attackers of an attack-move actually strike (roadmap 12-03 items 11, 15).
//! `cramped_table` writes the on-demand table; the asserting tests pin it.
use super::*;
use crate::BuildingKind;
use crate::game_world::terrain_fixtures::{Fixture, build, trees};

pub(super) fn tile(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Rows of the town: x of the gap's exit and y of the street through it.
const TOWN_X: i32 = 154;
const STREET_Y: i32 = 150;
/// Open ground has the same offsets around this street, west of the forest.
const OPEN_X: i32 = 60;
const OPEN_Y: i32 = 40;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Ground {
    Open,
    Cramped,
}

impl Ground {
    /// The scene's origin: the first house column and the street row.
    pub(super) fn origin(self) -> (i32, i32) {
        match self {
            Self::Open => (OPEN_X, OPEN_Y),
            Self::Cramped => (TOWN_X, STREET_Y),
        }
    }
}

/// The army fixture: a forest wall at x = 135..150 with a five-tile gap at
/// y = 148..152. Cramped adds a town of two-tile houses with one-tile
/// alleys east of the gap, owned by `town`, and tree clumps among them.
pub(super) fn scene(ground: Ground, town: PlayerId) -> Fixture {
    let mut f = build("army-forest");
    f.world.set_tick_hz(20);
    if ground == Ground::Open {
        return f;
    }
    let (ox, oy) = ground.origin();
    for column in 0..9 {
        for row in -4..=4 {
            let (x, y) = (ox + column * 3, oy - 1 + row * 3);
            if (column + row) % 5 == 2 {
                trees(&mut f.world, TileRect::from_xywh(x, y, 2, 2));
                continue;
            }
            f.world
                .insert_building(
                    town,
                    BuildingKind::House,
                    TileRect::from_xywh(x, y, 2, 2),
                    true,
                )
                .unwrap();
        }
    }
    f
}

/// The alley tiles of the town (rows between houses), nearest the gap first.
pub(super) fn alley_tiles(ground: Ground, count: usize) -> Vec<(i32, i32)> {
    let (ox, oy) = ground.origin();
    let mut tiles = Vec::new();
    for column in 3..9 {
        for row in [-1, 1, -2, 2, 0, -3, 3] {
            tiles.push((ox + column * 3 + 2, oy - 2 + row * 3));
            if tiles.len() == count {
                return tiles;
            }
        }
    }
    tiles
}

/// Twenty start tiles west of the gap (or the same offsets on open ground).
fn start_tiles(ground: Ground, count: usize) -> Vec<(i32, i32)> {
    let (ox, oy) = ground.origin();
    (0..count as i32)
        .map(|n| (ox - 40 + n % 5, oy - 4 + n / 5 * 2))
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Order {
    /// One scalar move per unit, each to its own alley tile.
    Each,
    /// The player's right click on the whole selection, as the server
    /// splits it: soldiers form one group, villagers move one by one.
    Group,
}

#[derive(Debug, Default)]
struct Arrival {
    arrived: usize,
    ordered: usize,
    refused: usize,
    /// Ticks of the slowest arrival, and their sum.
    last: u64,
    total: u64,
}

fn arrive(ground: Ground, kind: UnitKind, order: Order, ticks: u64) -> Arrival {
    let mut f = scene(ground, PlayerId(0));
    let goals = alley_tiles(ground, 20);
    let ids = start_tiles(ground, 20)
        .into_iter()
        .map(|(x, y)| f.world.spawn_kind(PlayerId(0), kind, tile(x, y)).unwrap())
        .collect::<Vec<_>>();
    let mut a = Arrival {
        ordered: ids.len(),
        ..Arrival::default()
    };
    match order {
        Order::Each => {
            for (&id, &(x, y)) in ids.iter().zip(&goals) {
                if f.world.issue_move(id, tile(x, y)).is_err() {
                    a.refused += 1;
                }
            }
        }
        // The server's `move_selection`: villagers never form a group, each
        // gets the clicked point as its own scalar order.
        Order::Group if kind == UnitKind::Villager => {
            let (x, y) = goals[0];
            for &id in &ids {
                if f.world.issue_move(id, tile(x, y)).is_err() {
                    a.refused += 1;
                }
            }
            f.world
                .share_selection_waypoint(&ids, tile(x, y), false, false);
        }
        Order::Group => {
            let (x, y) = goals[0];
            if f.world
                .issue_formation_move(
                    PlayerId(0),
                    &ids,
                    aoe_core::Formation::Line,
                    tile(x, y),
                    false,
                    false,
                )
                .is_err()
            {
                a.refused = ids.len();
            }
        }
    }
    // Arrival: inside the town (or its open stand-in), past the gap.
    let (ox, _) = ground.origin();
    let mut arrived_at = vec![None; ids.len()];
    for tick in 1..=ticks {
        f.world.advance();
        for (n, &id) in ids.iter().enumerate() {
            let at = f.world.unit(id).unwrap().position.tile_floor();
            if arrived_at[n].is_none() && at.x >= ox + 6 {
                arrived_at[n] = Some(tick);
            }
        }
    }
    for t in arrived_at.into_iter().flatten() {
        a.arrived += 1;
        a.last = a.last.max(t);
        a.total += t;
    }
    a
}

#[derive(Debug, Default)]
struct Engagement {
    ordered: usize,
    /// Attackers that struck at least once.
    struck: usize,
    /// Defenders killed.
    killed: usize,
    defenders: usize,
    /// Enemy houses destroyed.
    razed: usize,
    houses: usize,
}

pub(super) const ARMY: [UnitKind; 4] = [
    UnitKind::Militia,
    UnitKind::Archer,
    UnitKind::Spearman,
    UnitKind::Militia,
];

/// Thirty attackers attack-move into thirty defenders standing in the
/// alleys (on open ground, at the same offsets).
fn engage(ground: Ground, ticks: u64) -> Engagement {
    let mut f = scene(ground, PlayerId(1));
    f.world.set_fog_disabled(true);
    let (ox, oy) = ground.origin();
    let defenders = alley_tiles(ground, 30)
        .into_iter()
        .enumerate()
        .map(|(n, (x, y))| {
            f.world
                .spawn_kind(PlayerId(1), ARMY[n % 4], tile(x, y))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let attackers = (0..30)
        .map(|n| {
            let (x, y) = (ox - 36 + n % 5, oy - 6 + n / 5 * 2);
            f.world
                .spawn_kind(PlayerId(0), ARMY[n as usize % 4], tile(x, y))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let houses = f
        .world
        .buildings()
        .filter(|b| b.player == PlayerId(1))
        .map(|b| b.id)
        .collect::<Vec<_>>();
    let goal = tile(ox + 20, oy);
    f.world
        .issue_player_formation_move(
            PlayerId(0),
            &attackers,
            aoe_core::Formation::Line,
            goal,
            false,
            true,
        )
        .unwrap();
    let first = |w: &GameWorld, id: EntityId| w.units[w.lookup[&id]].next_hit_tick;
    let start = attackers
        .iter()
        .map(|&id| first(&f.world, id))
        .collect::<Vec<_>>();
    let mut struck = vec![false; attackers.len()];
    for _ in 0..ticks {
        f.world.advance();
        for (n, &id) in attackers.iter().enumerate() {
            if f.world.lookup.contains_key(&id) && first(&f.world, id) != start[n] {
                struck[n] = true;
            }
        }
    }
    Engagement {
        ordered: attackers.len(),
        struck: struck.iter().filter(|s| **s).count(),
        killed: defenders
            .iter()
            .filter(|&&id| f.world.unit(id).is_none_or(|u| u.hp == 0))
            .count(),
        defenders: defenders.len(),
        razed: houses
            .iter()
            .filter(|&&id| f.world.building(id).is_none())
            .count(),
        houses: houses.len(),
    }
}

/// An early raid as the Rust AI sends it: twenty soldiers attack one house
/// deep in a town where twelve villagers and four soldiers stand, or
/// attack-move to its middle. Returns (units killed, houses razed, blows).
fn raid(attack_move: bool, ticks: u64) -> (usize, usize, u64) {
    let mut f = scene(Ground::Cramped, PlayerId(1));
    f.world.set_fog_disabled(true);
    let (ox, oy) = Ground::Cramped.origin();
    let defenders = alley_tiles(Ground::Cramped, 16)
        .into_iter()
        .enumerate()
        .map(|(n, (x, y))| {
            let kind = if n % 4 == 0 {
                UnitKind::Militia
            } else {
                UnitKind::Villager
            };
            f.world.spawn_kind(PlayerId(1), kind, tile(x, y)).unwrap()
        })
        .collect::<Vec<_>>();
    let raiders = (0..20)
        .map(|n| {
            let at = tile(ox - 36 + n % 5, oy - 6 + n / 5 * 2);
            f.world
                .spawn_kind(PlayerId(0), UnitKind::Militia, at)
                .unwrap()
        })
        .collect::<Vec<_>>();
    let houses = f
        .world
        .buildings()
        .filter(|b| b.player == PlayerId(1))
        .map(|b| (b.id, b.footprint.min))
        .collect::<Vec<_>>();
    if attack_move {
        f.world
            .issue_player_formation_move(
                PlayerId(0),
                &raiders,
                aoe_core::Formation::Line,
                tile(ox + 20, oy),
                false,
                true,
            )
            .unwrap();
    } else {
        let deep = houses
            .iter()
            .filter(|(_, at)| at.x >= ox + 18)
            .min_by_key(|(_, at)| (at.y - oy).abs())
            .unwrap()
            .0;
        f.world
            .issue_player_attack(PlayerId(0), &raiders, deep)
            .unwrap();
    }
    let next = |w: &GameWorld, id: EntityId| w.units[w.lookup[&id]].next_hit_tick;
    let mut last = raiders
        .iter()
        .map(|&id| next(&f.world, id))
        .collect::<Vec<_>>();
    let mut blows = 0;
    for _ in 0..ticks {
        f.world.advance();
        for (n, &id) in raiders.iter().enumerate() {
            if f.world.lookup.contains_key(&id) {
                let now = next(&f.world, id);
                blows += u64::from(now != last[n]);
                last[n] = now;
            }
        }
    }
    let killed = defenders
        .iter()
        .filter(|&&id| f.world.unit(id).is_none_or(|u| u.hp == 0))
        .count();
    let razed = houses
        .iter()
        .filter(|(id, _)| f.world.building(*id).is_none())
        .count();
    (killed, razed, blows)
}

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.cache/cramped");

/// Writes the table when `.cache/cramped/enabled` exists (like `table.rs`).
#[test]
fn cramped_table() {
    if std::fs::metadata(format!("{ROOT}/enabled")).is_err() {
        return;
    }
    let mut out = String::new();
    for ground in [Ground::Open, Ground::Cramped] {
        for kind in [UnitKind::Villager, UnitKind::Militia] {
            for order in [Order::Each, Order::Group] {
                let a = arrive(ground, kind, order, 3_000);
                out += &format!(
                    "arrival {ground:?} {kind:?} {order:?}: {}/{} refused {} mean {} last {}\n",
                    a.arrived,
                    a.ordered,
                    a.refused,
                    a.total / a.arrived.max(1) as u64,
                    a.last
                );
            }
        }
        let e = engage(ground, 1_800);
        out += &format!(
            "engage {ground:?}: struck {}/{} killed {}/{} razed {}/{}\n",
            e.struck, e.ordered, e.killed, e.defenders, e.razed, e.houses
        );
    }
    for attack_move in [false, true] {
        let (killed, razed, blows) = raid(attack_move, 1_800);
        out += &format!(
            "raid attack_move={attack_move}: units killed {killed}/16 houses razed {razed} blows {blows}\n"
        );
    }
    std::fs::write(format!("{ROOT}/table.txt"), out).unwrap();
}

/// Before 12-03 the attack-move razed 4 of 67 houses and killed none of the
/// 30 defenders in 90 s; open ground killed 29.
#[test]
fn cramped_attack_move_fights_the_defenders_not_the_houses() {
    let e = engage(Ground::Cramped, 1_800);
    assert_eq!(e.razed, 0, "{e:?}");
    assert!(e.killed >= 10, "{e:?}");
}

/// Villagers and soldiers take the same routes: only walking speed differs.
#[test]
fn villagers_arrive_like_soldiers_through_the_town() {
    for order in [Order::Each, Order::Group] {
        let v = arrive(Ground::Cramped, UnitKind::Villager, order, 3_000);
        let m = arrive(Ground::Cramped, UnitKind::Militia, order, 3_000);
        assert_eq!((v.arrived, v.refused), (20, 0), "{order:?} {v:?}");
        assert_eq!((m.arrived, m.refused), (20, 0), "{order:?} {m:?}");
    }
}
