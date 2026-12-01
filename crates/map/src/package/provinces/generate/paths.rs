//! Package-time walking distances. Each tile is visited at most once in a
//! window. A crossing outside the seat's connected walking ground gets no
//! travel estimate.
use super::*;
use std::collections::VecDeque;
use window::Surface;

pub(super) const UNREACHABLE: u32 = u32::MAX;

pub(super) fn walkable(a: Surface, b: Surface) -> bool {
    a.passable && b.passable && a.level.abs_diff(b.level) <= 1
}

pub(super) fn distances(window: &Window, ids: &[u64], provinces: &[Province]) -> Vec<u32> {
    let mut steps = vec![UNREACHABLE; ids.len()];
    let mut frontier = VecDeque::new();
    for province in provinces {
        let index = window.index(province.seat);
        if window.surfaces[index].passable {
            steps[index] = 0;
            frontier.push_back(index);
        }
    }
    while let Some(at) = frontier.pop_front() {
        let tile = window.tile(at);
        for next in neighbors(tile) {
            if !window.inside(next) {
                continue;
            }
            let next = window.index(next);
            if steps[next] == UNREACHABLE
                && ids[next] == ids[at]
                && walkable(window.surfaces[at], window.surfaces[next])
            {
                steps[next] = steps[at] + 1;
                frontier.push_back(next);
            }
        }
    }
    steps
}
