//! Two long mixed lines that march into each other fall at the watched pace.
use super::{alive, at, look};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, Formation, PlayerId, Seed, WorldConfig};

const WIDE: i32 = 30;

/// The dead of both sides after each ten seconds of two minutes.
fn dead(watched: bool) -> Vec<usize> {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(5)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, watched);
    let sides: [Vec<EntityId>; 2] = [0, 1].map(|side| {
        let mut men = Vec::new();
        // Two ranks of swords in front, one of bows behind.
        for (rank, kind) in [UnitKind::Champion, UnitKind::Champion, UnitKind::Arbalester]
            .into_iter()
            .enumerate()
        {
            let back = rank as i32;
            let x = if side == 0 { 96 - back } else { 104 + back };
            for n in 0..WIDE {
                let y = 100 - WIDE / 2 + n;
                men.push(world.spawn_kind(PlayerId(side), kind, at(x, y)).unwrap());
            }
        }
        men
    });
    for (side, men) in sides.iter().enumerate() {
        let x = if side == 0 { 104 } else { 96 };
        world
            .issue_formation_move(
                PlayerId(side as u16),
                men,
                Formation::Line,
                at(x, 100),
                false,
                true,
            )
            .unwrap();
    }
    let span = 10 * u64::from(world.config().tick_hz);
    let curve = (0..12)
        .map(|_| {
            for _ in 0..span {
                world.advance();
            }
            sides.iter().map(|men| men.len() - alive(&world, men)).sum()
        })
        .collect();
    assert_eq!(world.combat.held.folded > 0, !watched);
    curve
}

#[test]
fn two_long_lines_fall_at_the_watched_pace() {
    let watched = dead(true);
    let held = dead(false);
    eprintln!("dead by ten seconds: watched {watched:?}, held {held:?}");
    for (span, (&w, &h)) in watched.iter().zip(&held).enumerate() {
        assert!(
            h.abs_diff(w) <= (w * 3 / 10).max(8),
            "after {}s: {h} dead held, {w} watched; watched {watched:?}, held {held:?}",
            (span + 1) * 10
        );
    }
}
