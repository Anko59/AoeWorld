//! Short clicks on open ground: every man takes about the shortest way to his
//! place, and an order never sends anybody back to the middle of the army.
//! The owner, 26 December 2026: "they don't take the fastest route" and
//! "sometimes they go back in force over short distances" (#1669, #2317).
use super::super::super::group_baseline::forest;
use super::*;
use aoe_core::{Formation, TileRect};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The ground around the scenes, in tiles.
const AREA: (i32, i32, i32, i32) = (20, 10, 110, 80);

/// One man's march, in units of 1/1024 tile.
#[derive(Debug)]
struct Walk {
    walked: i64,
    /// The shortest way over the tiles from his start to where he ended.
    shortest: i64,
    /// The most he ever went away from there again, along that same measure.
    back: i64,
}

/// The shortest way from every tile to `goal`, eight directions a step.
struct Ways(Vec<i64>);

impl Ways {
    fn slot(tile: TileCoord) -> Option<usize> {
        let (x, y) = (tile.x - AREA.0, tile.y - AREA.1);
        ((0..AREA.2).contains(&x) && (0..AREA.3).contains(&y)).then(|| (y * AREA.2 + x) as usize)
    }

    fn new(w: &GameWorld, goal: TileCoord) -> Self {
        let mut ways = vec![i64::MAX; (AREA.2 * AREA.3) as usize];
        ways[Self::slot(goal).unwrap()] = 0;
        let mut open = BinaryHeap::from([Reverse((0_i64, goal))]);
        while let Some(Reverse((cost, at))) = open.pop() {
            if ways[Self::slot(at).unwrap()] < cost {
                continue;
            }
            for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                let next = TileCoord::new(at.x + dx, at.y + dy);
                let Some(slot) = Self::slot(next) else {
                    continue;
                };
                let cost = cost + if dx != 0 && dy != 0 { 1448 } else { 1024 };
                if next != at
                    && cost < ways[slot]
                    && w.unit_step_clear(UnitKind::Militia, next, at).unwrap()
                    && w.building_step_clear(next, at)
                {
                    ways[slot] = cost;
                    open.push(Reverse((cost, next)));
                }
            }
        }
        Self(ways)
    }

    fn left(&self, at: WorldPosition) -> i64 {
        let tile = at.tile_floor();
        let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)));
        around
            .map(|(dx, dy)| TileCoord::new(tile.x + dx, tile.y + dy))
            .filter_map(|tile| Some((tile, self.0[Self::slot(tile)?])))
            .filter(|&(_, way)| way < i64::MAX)
            .map(|(tile, way)| way + apart(center(tile.x, tile.y), at))
            .min()
            .unwrap()
    }
}

fn apart(a: WorldPosition, b: WorldPosition) -> i64 {
    let (x, y) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    (x * x + y * y).isqrt()
}

fn meadow(woods: &[(i32, i32, i32, i32)]) -> GameWorld {
    let mut w = wide_world();
    // A person's own army, seen by them: the roads and steps of the game.
    w.set_human_seats(&[PlayerId(0)]);
    w.set_fog_disabled(true);
    for &(x, y, width, height) in woods {
        forest(&mut w, TileRect::from_xywh(x, y, width, height));
    }
    w
}

fn company(w: &mut GameWorld, x: i32, y: i32, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(x + n / 10, y + n % 10),
            )
            .unwrap()
        })
        .collect()
}

fn click(w: &mut GameWorld, ids: &[EntityId], x: i32, y: i32) {
    let goal = center(x, y);
    w.issue_formation_move(PlayerId(0), ids, Formation::Line, goal, false, false)
        .unwrap();
}

/// Lets the army walk until it rests and measures every man's way.
fn march(w: &mut GameWorld, ids: &[EntityId]) -> Vec<Walk> {
    let at = |w: &GameWorld, id| w.unit(id).unwrap().position;
    let mut steps = ids.iter().map(|&id| vec![at(w, id)]).collect::<Vec<_>>();
    for _ in 0..w.config.ticks(20 * 120) {
        w.advance();
        for (steps, &id) in steps.iter_mut().zip(ids) {
            steps.push(at(w, id));
        }
        if ids.iter().all(|&id| !w.unit(id).unwrap().moving) {
            break;
        }
    }
    let placed = |&&id: &&EntityId| Some(at(w, id)) == w.formation_destination_slot(id);
    let arrived = ids.iter().filter(placed).count();
    assert_eq!(arrived, ids.len(), "men in their places");
    steps
        .into_iter()
        .map(|steps| {
            let ways = Ways::new(w, steps[steps.len() - 1].tile_floor());
            let (mut nearest, mut back) = (i64::MAX, 0);
            for &step in &steps {
                let left = ways.left(step);
                nearest = nearest.min(left);
                back = back.max(left - nearest);
            }
            Walk {
                walked: steps.windows(2).map(|two| apart(two[0], two[1])).sum(),
                shortest: ways.left(steps[0]),
                back,
            }
        })
        .collect()
}

/// Together at most a tenth more than the shortest ways; nobody more than a
/// tile and a half back, the room of stepping round a comrade.
fn assert_straight(scene: &str, walks: &[Walk]) {
    let walked = walks.iter().map(|walk| walk.walked).sum::<i64>();
    let shortest = walks.iter().map(|walk| walk.shortest).sum::<i64>();
    let back = walks.iter().map(|walk| walk.back).max().unwrap();
    let turned = walks.iter().filter(|walk| walk.back > 1536).count();
    let found = format!(
        "{scene}: walked {walked} of {shortest}, {turned} of {} men went back, at most {back}",
        walks.len()
    );
    assert!(walked * 10 <= shortest * 11 && turned == 0, "{found}");
}

#[test]
fn a_short_click_past_a_house_or_a_wood_is_walked_straight() {
    for (tiles, wood) in [
        (12, (47, 46, 3, 4)),
        (20, (51, 46, 4, 4)),
        (20, (51, 42, 4, 5)),
        (28, (55, 43, 4, 6)),
        (28, (54, 38, 6, 10)),
    ] {
        let mut w = meadow(&[wood]);
        let foot = company(&mut w, 40, 40, 40);
        click(&mut w, &foot, 41 + tiles, 45);
        let walks = march(&mut w, &foot);
        assert_straight(&format!("{tiles} tiles past {wood:?}"), &walks);
    }
}

#[test]
fn an_army_ordered_again_on_its_way_walks_on_from_where_it_is() {
    let mut w = meadow(&[(66, 44, 4, 8)]);
    let foot = company(&mut w, 40, 40, 60);
    click(&mut w, &foot, 90, 42);
    for _ in 0..w.config.ticks(20 * 8) {
        w.advance();
    }
    // The wood now lies between the army and its new goal.
    click(&mut w, &foot, 84, 56);
    let walks = march(&mut w, &foot);
    assert_straight("ordered again", &walks);
}

/// The middle of this army lies between its halves, before a wood that the
/// first half has already passed.
#[test]
fn the_half_that_is_ahead_does_not_come_back_for_the_other() {
    let mut w = meadow(&[(56, 41, 4, 8)]);
    let behind = company(&mut w, 40, 40, 20);
    let ahead = company(&mut w, 62, 40, 20);
    let all = [&behind[..], &ahead].concat();
    click(&mut w, &all, 84, 45);
    let walks = march(&mut w, &all);
    assert_straight("half an army ahead", &walks);
}
