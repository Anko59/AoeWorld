//! How closely a mover may pass the bodies around it on this tick.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct SweepPolicy {
    pub(super) file: Option<aoe_core::EntityId>,
    pub(super) soft: bool,
    pub(super) work_squeeze: bool,
    /// A work approach whose granted squeeze still did not move it.
    pub(super) stalled_work: bool,
    pub(super) narrow_water: bool,
    pub(super) blocked: u16,
}

impl GameWorld {
    pub(super) fn sweep_policy(
        &self,
        index: usize,
        from: WorldPosition,
        unit: &crate::GameUnit,
    ) -> SweepPolicy {
        // Melee may strike within reach while still approaching its preferred
        // point. Other traffic keeps full separation until its bounded squeeze.
        let attack = unit.attack_target;
        let crowded = attack
            .and_then(|target| self.attack_goal(target, unit.player))
            .is_some_and(|goal| self.melee_contact_traffic(unit.id, &goal));
        // A persistently blocked group member earns the same bounded friendly
        // passing clearance as an independent mover. Group membership must not
        // make parked friendly bodies an unbreakable wall.
        let obstruction = self.units[index].obstruction;
        let soft = crowded
            || (attack.is_none()
                && obstruction.is_some_and(|o| {
                    let (x, y) = (
                        i64::from(o.goal.x) - i64::from(from.x),
                        i64::from(o.goal.y) - i64::from(from.y),
                    );
                    o.pass_until > self.tick.0
                        && (x * x + y * y > 2048 * 2048
                            || self
                                .formation_destination_slot(unit.id)
                                .is_some_and(|goal| {
                                    let dx = i64::from(goal.x) - i64::from(from.x);
                                    let dy = i64::from(goal.y) - i64::from(from.y);
                                    dx * dx + dy * dy > 2048 * 2048
                                })
                            || self.free_work_approach(index, self.work_approach_goal(index, &o)))
                }));
        let work_squeeze = unit.kind == UnitKind::Villager
            && obstruction.is_some()
            && self.crowded_resource_approach(unit.id);
        let narrow_water = unit.kind.is_naval() && unit.moving && self.narrow_water_lane(from);
        // On a deck or in a one-lane passage a player's own bodies that are
        // not travelling the same way (oncoming or standing) pass through each
        // other, so a head-on meeting can never lock the lane for anyone.
        // Inside a one-lane passage a single file's own members pass through
        // each other: a knot of friendly bodies at the mouth cannot lock it.
        // Both passes are last resorts for a body that has stayed blocked, so
        // the group lookup waits for 16 blocked ticks (the same answer).
        let blocked = obstruction.map_or(0, |o| o.blocked);
        let file = (blocked >= 16)
            .then(|| self.single_file_group(index))
            .flatten()
            .filter(|_| {
                self.near_deck(from)
                    || (blocked >= 64 && self.static_clearance(unit.kind, from.tile_floor()) <= 1)
            });
        let stalled_work = soft && attack.is_none() && self.stalled_work_approach(index);
        SweepPolicy {
            file,
            soft,
            work_squeeze,
            stalled_work,
            narrow_water,
            blocked,
        }
    }
}
