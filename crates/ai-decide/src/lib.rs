//! One reduced AI decision, shared byte for byte by the native backend and the
//! WASM guest. The observation and the orders are flat little-endian records,
//! so the same bytes cross the host boundary in both backends (#2384).
//!
//! Observation: `tick, param, count` (u32 each), then `count` entities of five
//! u32: `id`, `owner | kind << 8` (owner 0 mine, 1 enemy, 2 resource; kind
//! below 2 is a worker, otherwise a soldier), `x`, `y`, `hp`.
//! Orders: `count` (u32), then `count` records of four u32: `verb`, `unit`, `a`, `b`.
#[cfg(target_arch = "wasm32")]
mod guest;
mod revision;

pub use revision::REVISION;

pub const MOVE: u32 = 0;
pub const ATTACK: u32 = 1;
pub const GATHER: u32 = 2;
/// The per-decision order budget, like the real bots' order budgets.
pub const ORDER_BUDGET: usize = 64;

const WORDS: usize = 5;

fn word(bytes: &[u8], index: usize) -> u32 {
    let at = index * 4;
    bytes
        .get(at..at + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn dist2(ax: i32, ay: i32, bx: i32, by: i32) -> i64 {
    let (dx, dy) = (i64::from(ax) - i64::from(bx), i64::from(ay) - i64::from(by));
    dx * dx + dy * dy
}

/// Decide for one bot. Soldiers attack the nearest enemy in reach or march on
/// the enemy centroid; workers gather from the nearest resource.
pub fn decide(observation: &[u8]) -> Vec<u8> {
    let param = word(observation, 1) as i32;
    let count = (word(observation, 2) as usize).min(observation.len() / (WORDS * 4));
    let entity = |i: usize| {
        let base = 3 + i * WORDS;
        let tag = word(observation, base + 1);
        (
            word(observation, base),
            tag & 0xff,
            tag >> 8,
            word(observation, base + 2) as i32,
            word(observation, base + 3) as i32,
        )
    };
    let (mut sum_x, mut sum_y, mut enemies) = (0i64, 0i64, 0i64);
    for i in 0..count {
        let (_, owner, _, x, y) = entity(i);
        if owner == 1 {
            sum_x += i64::from(x);
            sum_y += i64::from(y);
            enemies += 1;
        }
    }
    let (cx, cy) = match enemies {
        0 => (0, 0),
        n => ((sum_x / n) as i32, (sum_y / n) as i32),
    };
    let reach = i64::from(param) * i64::from(param);
    let mut orders: Vec<[u32; 4]> = Vec::new();
    for i in 0..count {
        if orders.len() == ORDER_BUDGET {
            break;
        }
        let (id, owner, kind, x, y) = entity(i);
        if owner != 0 {
            continue;
        }
        let want = if kind < 2 { 2 } else { 1 };
        let mut best: Option<(i64, u32)> = None;
        for j in 0..count {
            let (other, other_owner, _, ox, oy) = entity(j);
            if other_owner == want {
                let d = dist2(x, y, ox, oy);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, other));
                }
            }
        }
        orders.push(match best {
            Some((d, target)) if kind < 2 => [GATHER, id, target, d as u32],
            Some((d, target)) if d <= reach => [ATTACK, id, target, 0],
            _ => [MOVE, id, (cx + (id as i32 % 3) * param) as u32, cy as u32],
        });
    }
    let mut out = Vec::with_capacity(4 + orders.len() * 16);
    out.extend_from_slice(&(orders.len() as u32).to_le_bytes());
    for order in orders {
        for w in order {
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    out
}
