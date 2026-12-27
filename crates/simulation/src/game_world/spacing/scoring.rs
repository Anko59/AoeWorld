//! Integer depths for the six rings of idle separation. Positions are
//! relative to the body taking the step, never absolute map coordinates.
use super::{PUSH, Separation};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Lower {
    x: i32,
    y: i32,
    reach: i32,
    copies: u32,
}

impl Lower {
    pub(super) fn new(x: i32, y: i32, reach: i32) -> Self {
        Self {
            x,
            y,
            reach,
            copies: 1,
        }
    }
}

/// A stack can contain many identical bodies. Its contribution to every
/// candidate is the same integer depth multiplied by the number of copies.
pub(super) fn group(lowers: &mut Vec<Lower>) {
    lowers.sort_unstable();
    lowers.dedup_by(|next, kept| {
        if (next.x, next.y, next.reach) != (kept.x, kept.y, kept.reach) {
            return false;
        }
        kept.copies += next.copies;
        true
    });
}

/// Neighbours start within a radius sum plus 512 per axis. The widest
/// radius is 512 and a step is at most 512, so differences fit in ±2048.
/// Even nine full samples of 96 bodies contribute less than a million.
#[inline]
pub(super) fn burial(lowers: &[Lower], x: i32, y: i32, limit: u32) -> u32 {
    let mut total = 0;
    for lower in lowers {
        let (dx, dy) = (x - lower.x, y - lower.y);
        let squared = dx * dx + dy * dy;
        if squared < lower.reach * lower.reach {
            total += (lower.reach as u32 - (squared as u32).isqrt()) * lower.copies;
            if total >= limit {
                break;
            }
        }
    }
    total
}

const STEPS: [(i32, i32); 96] = {
    const DIRECTIONS: [(i64, i64); 16] = [
        (256, 0),
        (181, 181),
        (0, 256),
        (-181, 181),
        (-256, 0),
        (-181, -181),
        (0, -256),
        (181, -181),
        (236, 98),
        (98, 236),
        (-98, 236),
        (-236, 98),
        (-236, -98),
        (-98, -236),
        (98, -236),
        (236, -98),
    ];
    let mut steps = [(0, 0); 96];
    let mut i = 0;
    while i < steps.len() {
        let (x, y) = DIRECTIONS[i % DIRECTIONS.len()];
        let length = (PUSH / 8) << (i / DIRECTIONS.len());
        steps[i] = ((x * length / 256) as i32, (y * length / 256) as i32);
        i += 1;
    }
    steps
};

/// Try exits as soon as they are seen. Partial progress follows in depth,
/// ring and heading order. A squeeze gets the same order, including exits.
pub(super) fn separation_step(
    lowers: &mut Vec<Lower>,
    mut clear: impl FnMut(i32, i32, bool) -> bool,
) -> Separation {
    let here = burial(lowers, 0, 0, u32::MAX);
    if here == 0 {
        return Separation::Still;
    }
    group(lowers);
    // A step index orders first by ring and then by heading. Keep it
    // with the score so ties never depend on the order bodies were read.
    let mut ranked = [(0_u32, 0_u8); STEPS.len()];
    let mut count = 0;
    for (i, &(dx, dy)) in STEPS.iter().enumerate() {
        let depth = burial(lowers, dx, dy, here);
        if depth == 0 && clear(dx, dy, false) {
            return Separation::Step(dx, dy);
        }
        if depth < here {
            ranked[count] = (depth, i as u8);
            count += 1;
        }
    }
    if count == 0 {
        return Separation::Still;
    }
    let ranked = &mut ranked[..count];
    ranked.sort_unstable();
    for squeeze in [false, true] {
        for &(depth, i) in ranked.iter() {
            if depth == 0 && !squeeze {
                continue;
            }
            let (dx, dy) = STEPS[usize::from(i)];
            if clear(dx, dy, squeeze) {
                return Separation::Step(dx, dy);
            }
        }
    }
    Separation::Blocked
}
