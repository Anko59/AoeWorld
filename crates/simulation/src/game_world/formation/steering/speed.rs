//! Physical pace and conservative movement certificates for ordinary groups.
use super::*;
use crate::game_world::economy::road_pace;

impl GameWorld {
    /// Group members proposed a step since the world began.
    pub(crate) fn members_steered(&self) -> u64 {
        self.agenda
            .visited(crate::game_world::agenda::Phase::Member)
    }

    /// Every member's earned distance is at most ceil(1.5 * pace), capped
    /// at 512. Integer direction rounding adds less than one subunit; two
    /// extra subunits make the ordered-batch separation certificate strict.
    pub(crate) fn formation_step_bound(&self) -> i32 {
        let groups = self.formations.active.values().collect::<Vec<_>>();
        crate::game_world::parallel::par_map_each(&groups, |group| {
            // A just-woken rank can spend several ticks of credit.
            // Certification must cover that whole displacement, even
            // for a homogeneous company of slow units.
            if group.members.iter().any(|m| m.carry >= FRACTION) {
                return 514;
            }
            let mut bound = (u128::from(group.pace.0) * 3).div_ceil(u128::from(group.pace.1) * 2);
            if let Some(first) = group.members.first() {
                let unit = self.units[self.lookup[&first.id]].state;
                if group.members.iter().all(|member| {
                    let other = self.units[self.lookup[&member.id]].state;
                    self.group_work.members(1);
                    other.kind == unit.kind && other.player == unit.player
                }) {
                    // Every member has this current physical cap, including
                    // upgrades after anchor arrival. Mixed groups retain
                    // the conservative 1.5x-pace bound.
                    let (mut speed, denominator) = self.movement_speed(unit.kind, unit.player);
                    // Members can stand on different tiles: cover the fastest
                    // possible road step, even if the first member is on grass.
                    if !self.economy.roads.is_empty() && !unit.kind.is_naval() {
                        speed = road_pace((speed, denominator), true).0;
                    }
                    bound = bound.min(u128::from(speed.div_ceil(denominator)));
                }
            }
            bound.min(512) as i32 + 2
        })
        .into_iter()
        .max()
        .unwrap_or(2)
    }

    pub(crate) fn formation_motion(&self, index: usize) -> Option<Motion> {
        let unit = &self.units[index];
        if unit.state.kind.is_trebuchet() && self.trebuchet_transforming(unit.state.id) {
            return None;
        }
        self.group_work.members(1);
        let leader = unit.formation?;
        let group = self.formations.get(&leader)?;
        let member = &group.members[group.member_index(unit.state.id)?];
        if member.detached {
            return None;
        }
        let navigating = self.units[self.lookup[&leader]].order.is_some();
        let own = self.movement_speed(unit.state.kind, unit.state.player);
        // Catch-up belongs to a trailing body. One at its place in the ranks
        // or ahead of it goes at the pace of the slowest, on every order: a
        // rider never leaves the swordsmen of its army behind.
        let slot = group.slot_offset(member);
        let own = if member.progress >= group.progress + i64::from(slot.y) {
            slower(group.limited_speed(own), group.pace)
        } else {
            own
        };
        let credit =
            member.carry + matched_speed(group.pace, self.member_pace(group, &unit.state, own));
        Some(Motion {
            target: member.target,
            center: member.center,
            goal: member.goal,
            budget: (credit / FRACTION).min(512) as i32,
            carry: credit % FRACTION,
            navigating,
            final_leg: group.queue.is_empty(),
            done: member.arrived || (!navigating && member.stalled >= GIVE_UP_AFTER_TICKS),
            facing: group.facing,
            obstructed: false,
            path_progress: member.target_progress,
            neighbor_radius: 512,
            remaining: 0,
            near_center: false,
            certified: false,
            unseen: false,
            static_clear: group.static_covers(unit.state.position, unit.state.kind),
        })
    }
}

/// The slower of two speeds given as ratios.
fn slower(a: (u64, u64), b: (u64, u64)) -> (u64, u64) {
    if u128::from(b.0) * u128::from(a.1) < u128::from(a.0) * u128::from(b.1) {
        b
    } else {
        a
    }
}
