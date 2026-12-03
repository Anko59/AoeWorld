//! PR 0 of the group-movement rewrite (`docs/movement/group-movement-rewrite.md`
//! section 6): one scenario per owner symptom. Each test records what today's
//! code measures and asserts it exactly. Where the value is wrong by the
//! design's standard, a comment names the target and the PR that flips it.
//! Ticks are 20 Hz; positions are 1,024 subunits per tile.
use super::far_orders::{center, wide_world};
use super::*;
use aoe_core::{CombatStance, Formation};

mod arrival;
mod clash;
mod front;
mod jams;
/// `count` militia of `player` in rows of `columns`, one tile apart.
pub(super) fn block(
    w: &mut GameWorld,
    player: PlayerId,
    (x, y): (i32, i32),
    columns: usize,
    count: usize,
) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            let at = center(x + (n % columns) as i32, y + (n / columns) as i32);
            w.spawn_kind(player, UnitKind::Militia, at).unwrap()
        })
        .collect()
}

/// Trees: closed to walking and to route planning, as a generated forest is.
pub(super) fn forest(w: &mut GameWorld, rect: TileRect) {
    if let Terrain::Map { overlay, .. } = &mut w.terrain {
        overlay.add_footprint(rect).unwrap();
    }
    w.collision_closed(rect);
}

pub(super) fn tiles_between(a: WorldPosition, b: WorldPosition) -> i64 {
    let (x, y) = (
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
    );
    (x * x + y * y).isqrt() / 1024
}

/// Attackers of every hit since the last call. A victim keeps only its latest
/// hit, so two blows in one tick count once: the totals are lower bounds.
pub(super) fn new_hits(
    w: &GameWorld,
    victims: &[EntityId],
    seen: &mut std::collections::BTreeMap<EntityId, Tick>,
) -> Vec<EntityId> {
    let mut out = Vec::new();
    for &v in victims {
        // A corpse is removed after thirty seconds; nothing more to report.
        if let Some(hit) = w.unit(v).and_then(|u| u.last_hit)
            && seen.insert(v, hit.tick) != Some(hit.tick)
        {
            out.push(hit.attacker);
        }
    }
    out
}

/// Militia strike immediately when their cooldown advances. Unlike a victim's
/// last-hit field this observes every blow, including simultaneous attackers.
pub(super) fn new_melee_hits(
    w: &GameWorld,
    attackers: &[EntityId],
    seen: &mut std::collections::BTreeMap<EntityId, u64>,
) -> Vec<EntityId> {
    attackers
        .iter()
        .copied()
        .filter(|id| {
            let Some(&index) = w.lookup.get(id) else {
                return false;
            };
            let next = w.units[index].next_hit_tick;
            next > seen.insert(*id, next).unwrap_or(0)
        })
        .collect()
}

/// Print the numbers a later PR must beat; `--no-capture` shows them.
pub(super) fn note(name: &str, fields: &[(&str, i64)]) {
    let line = fields
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("group-baseline {name}: {line}");
}
