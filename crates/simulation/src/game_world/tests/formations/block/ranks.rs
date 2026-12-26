//! An ordinary right click: one body in dense ranks, on the way and at the end.
//! The owner's six remarks after the game of 25 December 2026 (#2317).
use super::super::super::group_baseline::forest;
use super::*;
use aoe_core::{Formation, TileRect};

const FOOT: i32 = 2 * 205;

fn spawn(w: &mut GameWorld, kind: UnitKind, count: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(PlayerId(0), kind, center(x + n / 10, y + n % 10))
                .unwrap()
        })
        .collect()
}

fn click(w: &mut GameWorld, ids: &[EntityId], x: i32, y: i32) {
    let goal = center(x, y);
    w.issue_formation_move(PlayerId(0), ids, Formation::Line, goal, false, false)
        .unwrap();
}

fn at(w: &GameWorld, id: EntityId) -> WorldPosition {
    w.unit(id).unwrap().position
}

fn apart(a: WorldPosition, b: WorldPosition) -> i32 {
    let (x, y) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    (x * x + y * y).isqrt() as i32
}

/// Walks until everybody rests; how many reference seconds is `limit`.
fn walk(w: &mut GameWorld, ids: &[EntityId], limit: u64) {
    for _ in 0..w.config.ticks(20 * limit) {
        w.advance();
        if ids.iter().all(|&id| !w.unit(id).unwrap().moving) {
            break;
        }
    }
    let late = ids
        .iter()
        .filter(|&&id| Some(at(w, id)) != w.formation_destination_slot(id))
        .count();
    assert_eq!(late, 0, "of {} not in their place", ids.len());
}

/// The distance to the nearest comrade, the middle one of the company.
fn spacing(w: &GameWorld, ids: &[EntityId]) -> i32 {
    let mut nearest = ids
        .iter()
        .map(|&id| {
            let others = ids.iter().filter(|&&other| other != id);
            others.map(|&other| apart(at(w, id), at(w, other))).min()
        })
        .map(Option::unwrap)
        .collect::<Vec<_>>();
    nearest.sort_unstable();
    nearest[nearest.len() / 2]
}

/// Trees standing alone, one in every four by four tiles.
fn lone_trees(w: &mut GameWorld, xs: std::ops::Range<i32>, ys: std::ops::Range<i32>) {
    for x in xs.step_by(4) {
        for y in ys.clone().step_by(4) {
            let shift = (x * 7 + y * 3).rem_euclid(3);
            forest(w, TileRect::from_xywh(x + shift, y + 2 - shift, 1, 1));
        }
    }
}

#[test]
fn a_general_and_a_ram_do_not_loosen_the_ranks_of_the_foot() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let archers = spawn(&mut w, UnitKind::Archer, 30, 46, 40);
    let foot = spawn(&mut w, UnitKind::Militia, 60, 40, 40);
    let rams = spawn(&mut w, UnitKind::BatteringRam, 2, 36, 44);
    let general = spawn(&mut w, UnitKind::General, 1, 50, 44);
    let all = [&archers[..], &foot, &rams, &general].concat();
    click(&mut w, &all, 90, 45);
    walk(&mut w, &all, 180);
    for company in [&foot, &archers] {
        let gap = spacing(&w, company);
        assert!(gap < FOOT * 3 / 2, "{gap} between two men on foot");
    }
    // Eastward: the farther east, the farther ahead.
    let last = |ids: &[EntityId]| ids.iter().map(|&id| at(&w, id).x).min().unwrap();
    let first = |ids: &[EntityId]| ids.iter().map(|&id| at(&w, id).x).max().unwrap();
    assert!(last(&foot) > first(&general), "the General behind the foot");
    assert!(last(&general) > first(&archers), "melee before ranged");
    assert!(last(&archers) > first(&rams), "siege last");
}

#[test]
fn trees_at_the_goal_take_their_own_tiles_and_not_the_ranks() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    lone_trees(&mut w, 80..104, 32..60);
    let foot = spawn(&mut w, UnitKind::Militia, 60, 40, 40);
    click(&mut w, &foot, 91, 45);
    walk(&mut w, &foot, 180);
    let gap = spacing(&w, &foot);
    assert!(gap < FOOT * 3 / 2, "{gap} between two men among trees");
    let goal = center(91, 45);
    let far = foot.iter().map(|&id| apart(at(&w, id), goal)).max();
    assert!(far.unwrap() < 7 * 1024, "{far:?} from the goal");
}

/// On the way: the block keeps its width between the trees, nobody walks
/// back, and nobody is left behind.
#[test]
fn a_company_passes_lone_trees_as_a_block_and_never_turns_back() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    lone_trees(&mut w, 70..130, 28..64);
    let foot = spawn(&mut w, UnitKind::Militia, 60, 40, 40);
    click(&mut w, &foot, 160, 45);
    let mut east = foot.iter().map(|&id| at(&w, id).x).collect::<Vec<_>>();
    let mut back = vec![0; foot.len()];
    let (mut wide, mut looks) = (0, 0);
    for _ in 0..w.config.ticks(20 * 240) {
        w.advance();
        for (n, &id) in foot.iter().enumerate() {
            let x = at(&w, id).x;
            back[n] += (east[n] - x).max(0);
            east[n] = x;
        }
        let mut xs = east.clone();
        xs.sort_unstable();
        // The whole company among the trees.
        if xs[3] > 74 * 1024 && xs[56] < 128 * 1024 {
            let mut ys = foot.iter().map(|&id| at(&w, id).y).collect::<Vec<_>>();
            ys.sort_unstable();
            looks += 1;
            wide += i32::from(ys[50] - ys[10] > 2 * 1024);
        }
        if foot.iter().all(|&id| !w.unit(id).unwrap().moving) {
            break;
        }
    }
    assert!(looks > 0, "never seen among the trees");
    assert!(wide * 4 > looks * 3, "a block in {wide} of {looks} ticks");
    let worst = back.iter().max().unwrap();
    assert!(*worst < 2 * 1024, "{worst} walked back by one man");
    walk(&mut w, &foot, 60);
}

/// Riders and rams in one selection, on a short click and on a long one.
#[test]
fn riders_wait_for_the_slowest_of_their_army() {
    for goal in [56, 120] {
        let mut w = wide_world();
        w.set_fog_disabled(true);
        let riders = spawn(&mut w, UnitKind::Scout, 10, 40, 40);
        let foot = spawn(&mut w, UnitKind::Militia, 30, 42, 40);
        let all = [&riders[..], &foot].concat();
        click(&mut w, &all, goal, 45);
        let mean = |w: &GameWorld, ids: &[EntityId]| {
            ids.iter().map(|&id| i64::from(at(w, id).x)).sum::<i64>() / ids.len() as i64
        };
        let mut lead = i64::MIN;
        for _ in 0..w.config.ticks(20 * 180) {
            w.advance();
            lead = lead.max(mean(&w, &riders) - mean(&w, &foot));
            if all.iter().all(|&id| !w.unit(id).unwrap().moving) {
                break;
            }
        }
        assert!(lead < 1024, "goal {goal}: riders {lead} ahead of the foot");
        walk(&mut w, &all, 60);
    }
}

#[test]
fn a_second_company_forms_up_behind_the_first() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let first = spawn(&mut w, UnitKind::Militia, 40, 60, 40);
    let second = spawn(&mut w, UnitKind::Militia, 40, 40, 40);
    // Both are sent at once: neither can know where the other will stand.
    click(&mut w, &first, 90, 45);
    click(&mut w, &second, 90, 45);
    let both = [&first[..], &second].concat();
    walk(&mut w, &both, 240);
    for company in [&first, &second] {
        let gap = spacing(&w, company);
        assert!(gap < FOOT * 3 / 2, "{gap} between two men");
    }
    let far = both.iter().map(|&id| apart(at(&w, id), center(90, 45)));
    assert!(far.max().unwrap() < 8 * 1024);
}
