//! Deterministic fed states: every bot sees the same world each tick, and bot
//! `i` differs only by its reach parameter, so decisions differ between bots.
pub const BOTS: usize = 20;

/// One world state: `[id, owner | kind << 8, x, y, hp]` per entity.
pub struct State {
    pub tick: u32,
    pub entities: Vec<[u32; 5]>,
}

/// The reach parameter of bot `bot` (tiles).
pub fn param(bot: usize) -> u32 {
    8 + 3 * bot as u32
}

/// `count` states of `entities` entities each: 25% mine (40% workers), 25%
/// enemy, 50% resources, scattered over a 256-tile map and drifting per tick.
pub fn states(count: usize, entities: usize) -> Vec<State> {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |modulus: u32| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as u32) % modulus
    };
    (0..count as u32)
        .map(|tick| State {
            tick,
            entities: (0..entities as u32)
                .map(|id| {
                    let (owner, kind) = match id % 4 {
                        0 => (0, next(5)),
                        1 => (1, 2 + next(3)),
                        _ => (2, 0),
                    };
                    [id, owner | kind << 8, next(256), next(256), 50 + next(100)]
                })
                .collect(),
        })
        .collect()
}

/// The observation bytes bot `bot` is fed for `state`.
pub fn encode(state: &State, bot: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + state.entities.len() * 20);
    for word in [state.tick, param(bot), state.entities.len() as u32] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    for entity in &state.entities {
        for word in entity {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
    out
}
