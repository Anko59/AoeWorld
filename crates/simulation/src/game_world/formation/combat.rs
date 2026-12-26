#[path = "combat/contacts.rs"]
mod contacts;
#[path = "combat/sectors.rs"]
mod sectors;
#[path = "combat/tests.rs"]
#[cfg(test)]
mod tests;
use super::*;
use crate::game_world::combat::{tick::Goal, unit_combat};
use crate::game_world::unit_index::presence::{PRESENCE_CELL_TILES, cell_bit, cell_mask};
use aoe_core::CombatStance;
use std::sync::OnceLock;

/// Ticks between an attack-move group's looks; groups are staggered by id.
const ENGAGE_CADENCE: u64 = 4;
/// Shared contacts only expand the local pursuit window around each soldier.
const GENERAL_CONTACT_RANGE: i64 = 12 * FIXED_SUBUNITS_PER_TILE as i64;
/// Beyond any soldier's sight and the General's contact range: a look never
/// reaches a contact farther than this from a member.
const LOOK_MARGIN_TILES: i32 = 24;

#[derive(Clone, Copy)]
struct GeneralSight {
    id: EntityId,
    position: WorldPosition,
    radius: i64,
}

/// Visible enemy units of one chunk, with the bits of the 8-tile cells
/// (`presence::cell_bit`) that hold any.
type Sighting = (u16, Vec<(EntityId, Goal)>);
/// The chunks the soldiers of one step can see into, for each player. The
/// first soldier who looks into a chunk reads it for all.
type Sightings = BTreeMap<(PlayerId, ChunkCoord), OnceLock<Sighting>>;
/// Visible enemy buildings in one 8-tile cell, with their obstacle priority.
type BuildingContacts = BTreeMap<ChunkCoord, Vec<(bool, EntityId, Goal)>>;

/// A group that looks now: what its soldiers share.
struct Lookout {
    player: PlayerId,
    /// A rival's army on its way where nobody watches it.
    strategic: bool,
    after_building: bool,
    marker: WorldPosition,
    general: Option<GeneralSight>,
    breach: Option<(EntityId, Goal)>,
    soldiers: Vec<Looker>,
}

/// A soldier who can take on an enemy, and what he sees of the ground.
struct Looker {
    id: EntityId,
    resume: Resume,
    tile: TileCoord,
    sight: i64,
    /// Whether he also answers what his General sees.
    led: bool,
    /// Tiles his look reaches to each side.
    reach: i32,
}

/// A soldier who takes on an enemy, and his way back to the march.
struct Release {
    id: EntityId,
    origin: WorldPosition,
    target: EntityId,
    resume: Resume,
    queue: PlayerMoveQueue,
}

impl GameWorld {
    /// Held fighters use the battle's targets. While an AI column travels
    /// outside the view, its own scheduled look and clash replace per-soldier
    /// opportunistic strikes. A settled garrison still needs its idle looks.
    pub(crate) fn has_collective_look(&self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let unit = &self.units[index];
        if unit.formation.is_none() {
            return self.combat.held.holds(id);
        }
        let u = &unit.state;
        (u.moving || u.planning || u.task == crate::UnitTask::Moving)
            && !u.kind.is_naval()
            && u.kind != crate::UnitKind::Villager
            && !self.vision.human_seats.contains(&u.player)
            && !self.watched_tile(u.position.tile_floor())
            && unit.formation.is_some_and(|leader| {
                !self.formations.waiting.contains(leader)
                    && self.formations.with_movement_goal(leader).is_some()
            })
    }

    /// Every `ENGAGE_CADENCE` ticks each attack-move group looks: every member
    /// that sees an enemy it could fight now (a free melee spot, or reach)
    /// breaks off and attacks it alone, and the others keep marching. Each
    /// chunk near the group is read once per look, and only chunks where
    /// another player is present at all. The way back to the slot travels with
    /// the attack (see `Resume`).
    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn engage_formations(&mut self, changed: &mut Vec<EntityId>) {
        self.passes.record(
            crate::game_world::Pass::EngageFilter,
            self.formations.active.len(),
        );
        let leaders = self
            .formations
            .active
            .iter()
            .filter(|(id, g)| {
                g.attack_move
                    && (u64::from(id.0) + self.tick.0)
                        .is_multiple_of(self.config.ticks(ENGAGE_CADENCE))
            })
            .map(|(&id, _)| id)
            .collect::<Vec<_>>();
        // Which of them look at all, and see anybody, is asked on the workers.
        let world = &*self;
        let looks = crate::game_world::parallel::par_map_each(&leaders, |&leader| {
            world.looks_for_enemies(leader, false)
        });
        let leaders = leaders
            .into_iter()
            .zip(looks)
            .filter_map(|(leader, looks)| looks.then_some(leader))
            .collect::<Vec<_>>();
        {
            let _span = self.ride_span("engage_look");
            self.engage_groups(&leaders, changed);
        }
        let _span = self.ride_span("engage_resume");
        self.advance_resumes(changed);
    }

    /// The look of unseen armies on their march turn.
    pub(super) fn look_on_march(&mut self, leaders: &[EntityId], changed: &mut Vec<EntityId>) {
        let leaders = leaders
            .iter()
            .copied()
            .filter(|&leader| self.looks_for_enemies(leader, true))
            .collect::<Vec<_>>();
        self.engage_groups(&leaders, changed);
    }

    /// Whether the group is due for a look and an enemy is within it.
    fn looks_for_enemies(&self, leader: EntityId, due: bool) -> bool {
        let Some(group) = self.formations.get(&leader) else {
            return false;
        };
        let player = self.units[self.lookup[&leader]].state.player;
        let strategic = self.marches_unseen(group, player);
        // One scan per second on the march. The separate clash step still
        // handles sudden encounters before movement.
        if strategic
            && !due
            && !((self.tick.0 + u64::from(leader.0)) / self.config.ticks(ENGAGE_CADENCE))
                .is_multiple_of(5)
        {
            return false;
        }
        group.breach.is_some() || self.group_enemy_within_look(group, player)
    }

    /// A rival's army on its way where nobody watches it.
    fn marches_unseen(&self, group: &Group, player: PlayerId) -> bool {
        group.breach.is_none()
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&player)
            && group.members.iter().all(|member| {
                self.lookup.get(&member.id).is_some_and(|&index| {
                    let u = &self.units[index].state;
                    !u.kind.is_naval() && !self.watched_tile(u.position.tile_floor())
                })
            })
    }

    /// The soldiers of all these groups look at the same moment, side by side
    /// on the workers, and those who can fight leave together. Their searches
    /// for a place follow in the combat step of this tick, side by side too.
    /// `looks_for_enemies` was asked first.
    fn engage_groups(&mut self, leaders: &[EntityId], changed: &mut Vec<EntityId>) {
        let released = self.releases(leaders);
        // Each group is rebuilt once, even when its carrier and its whole
        // front leave.
        let ids: Vec<_> = released.iter().map(|release| release.id).collect();
        self.leave_groups(&ids);
        for release in released {
            let Release {
                id,
                origin,
                target,
                resume,
                queue,
            } = release;
            self.arm_autonomous_attack(id, target, origin, Some(resume));
            if !queue.pending.is_empty() {
                self.move_queues.insert(id, queue);
            }
            changed.push(id);
        }
    }
}

/// The squares of side `size` (spatial chunks or presence cells) that a tile
/// rectangle touches.
pub(in crate::game_world) fn look_chunks(
    bounds: TileRect,
    size: i32,
) -> impl Iterator<Item = ChunkCoord> {
    let (x0, y0) = (bounds.min.x.div_euclid(size), bounds.min.y.div_euclid(size));
    let (x1, y1) = (
        (bounds.max.x - 1).div_euclid(size),
        (bounds.max.y - 1).div_euclid(size),
    );
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| ChunkCoord { x, y }))
}
