#[path = "combat/contacts.rs"]
mod contacts;
use super::*;
use crate::game_world::combat::{tick::Goal, unit_combat};
use crate::game_world::unit_index::presence::{PRESENCE_CELL_TILES, cell_bit, cell_mask};
use aoe_core::CombatStance;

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

/// Visible enemy units of one chunk, read once per group look and shared by
/// every member whose sight touches the chunk, with the bits of the 8-tile
/// cells (`presence::cell_bit`) that hold any.
type Contacts = BTreeMap<ChunkCoord, (u16, Vec<(EntityId, Goal)>)>;
/// Visible enemy buildings in one 8-tile cell, with their obstacle priority.
type BuildingContacts = BTreeMap<ChunkCoord, Vec<(bool, EntityId, Goal)>>;

/// Contacts are stable during this pass. Giving orders changes attack
/// positions but does not move anyone. Followers recheck their own stance
/// and access to a spot before peeling off.
#[derive(Default)]
struct Fronts {
    by_player: BTreeMap<PlayerId, (Contacts, BuildingContacts)>,
    picks: BTreeMap<(PlayerId, i32, i32, bool), Option<EntityId>>,
    reused: u64,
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
        let mut fronts = Fronts::default();
        for (leader, _) in leaders.into_iter().zip(looks).filter(|&(_, looks)| looks) {
            self.engage_group(leader, changed, &mut fronts);
        }
        self.route_metrics.sector_looks += fronts.picks.len() as u64;
        self.route_metrics.sector_support += fronts.reused;
        self.advance_resumes(changed);
    }

    /// The look of an unseen army on its march turn.
    pub(super) fn look_on_march(&mut self, leader: EntityId, changed: &mut Vec<EntityId>) {
        if self.looks_for_enemies(leader, true) {
            self.engage_group(leader, changed, &mut Fronts::default());
        }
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

    /// `looks_for_enemies` was asked first.
    fn engage_group(&mut self, leader: EntityId, changed: &mut Vec<EntityId>, fronts: &mut Fronts) {
        let Some(group) = self.formations.get(&leader) else {
            return;
        };
        let player = self.units[self.lookup[&leader]].state.player;
        let strategic = self.marches_unseen(group, player);
        let general = self
            .general_controller(leader)
            .and_then(|id| self.unit(id))
            .and_then(|unit| {
                let (_, _, sight) = self.unit_observer(&unit)?;
                Some(GeneralSight {
                    id: unit.id,
                    position: unit.position,
                    radius: i64::from(sight) * i64::from(FIXED_SUBUNITS_PER_TILE),
                })
            });
        let breach = group
            .breach
            .filter(|&id| self.breach_still_blocks(player, id))
            .and_then(|id| {
                let b = self.building(id)?;
                self.building_visible_to(player, b.footprint)
                    .then_some((id, Goal::Building(b.footprint)))
            });
        let lookers: Vec<_> = group
            .members
            .iter()
            .map(|m| (m.id, group.resume_at(m.goal)))
            .collect();
        let contacts = fronts.by_player.entry(player).or_default();
        let (units, buildings) = (&mut contacts.0, &mut contacts.1);
        let mut released = Vec::new();
        let mut seen = Vec::new();
        for (id, resume) in lookers {
            let Some(unit) = self.unit(id) else {
                continue;
            };
            if unit.hp == 0
                || unit.stance == CombatStance::NoAttack
                || unit.holds_relic
                || self.embarked(id)
                || (unit_combat(unit.kind).attack == 0 && unit.kind != UnitKind::Monk)
            {
                continue;
            }
            let Some((_, tile, los)) = self.unit_observer(&unit) else {
                continue;
            };
            let key = (
                player,
                tile.x.div_euclid(4),
                tile.y.div_euclid(4),
                group.continuing_after_building,
            );
            let shares = strategic
                && unit.stance == CombatStance::Aggressive
                && crate::game_world::combat::office::plain_weapon(unit.kind);
            let shared = if shares { fronts.picks.get(&key) } else { None };
            if let Some(&pick) = shared {
                if let Some(target) = pick
                    && self.attack_spot_free(id, target)
                {
                    fronts.reused += 1;
                    released.push((
                        id,
                        unit.position,
                        target,
                        resume,
                        self.detached_waypoints(id),
                    ));
                    continue;
                }
                // A miss by the first soldier must not silence an exposed
                // flank. Only the pursued soldier needs another look.
                if !self.combat.chased.contains(id) {
                    fronts.reused += 1;
                    continue;
                }
            }
            let general = general.filter(|g| self.general_controller(id) == Some(g.id));
            let sight = i64::from(los) * i64::from(FIXED_SUBUNITS_PER_TILE);
            let reach = sight.max(if general.is_some() {
                GENERAL_CONTACT_RANGE
            } else {
                0
            });
            let sees = |goal: Goal| {
                let d = goal.distance_squared(unit.position);
                (d <= sight * sight
                    || general.is_some_and(|g| {
                        d <= GENERAL_CONTACT_RANGE.pow(2)
                            && goal.distance_squared(g.position) <= g.radius * g.radius
                    }))
                .then_some(d)
            };
            let tiles = (reach / i64::from(FIXED_SUBUNITS_PER_TILE)) as i32 + 1;
            let bounds =
                TileRect::from_xywh(tile.x - tiles, tile.y - tiles, 2 * tiles + 1, 2 * tiles + 1)
                    .clamp(self.config.width_tiles, self.config.height_tiles);
            seen.clear();
            if shared.is_none()
                && let Some((enemy, goal)) = breach
                && let Some(d) = sees(goal)
            {
                seen.push((true, d, enemy));
            }
            if !unit.kind.targets_buildings_only() {
                for chunk in look_chunks(bounds, SPATIAL_CHUNK_TILES) {
                    let (cells, contacts) = units
                        .entry(chunk)
                        .or_insert_with(|| self.formation_unit_contacts(player, chunk));
                    if *cells & cell_mask(chunk, bounds) == 0 {
                        continue;
                    }
                    seen.extend(contacts.iter().filter_map(|&(enemy, goal)| {
                        let d = sees(goal)?;
                        // On a shared miss answer the attacker, not a
                        // bystander closer to the exposed soldier.
                        if shared.is_some()
                            && self.units[self.lookup[&enemy]].state.attack_target != Some(id)
                        {
                            return None;
                        }
                        Some((false, d, enemy))
                    }));
                }
            }
            let mut target = self.reachable_group_contact(id, &mut seen);
            // A resumed march has fresh sight, even on the same waypoint.
            if target.is_none()
                && shared.is_none()
                && self.enemy_buildings_near(bounds, player)
                && (!group.continuing_after_building
                    || unit.kind.targets_buildings_only()
                    || !self.defenders_ahead(player, unit.position, group.marker.position, units))
            {
                seen.clear();
                for cell in look_chunks(bounds, PRESENCE_CELL_TILES) {
                    let contacts = buildings
                        .entry(cell)
                        .or_insert_with(|| self.formation_building_contacts(player, cell));
                    seen.extend(contacts.iter().filter_map(|&(obstacle, enemy, goal)| {
                        // Use the opening after a breach. A wall still
                        // blocking the route is handled by breach above.
                        if obstacle && group.continuing_after_building {
                            return None;
                        }
                        sees(goal).map(|d| (obstacle, d, enemy))
                    }));
                }
                target = self.reachable_group_contact(id, &mut seen);
            }
            if shares && shared.is_none() {
                fronts.picks.insert(key, target);
            }
            if let Some(target) = target {
                released.push((
                    id,
                    unit.position,
                    target,
                    resume,
                    self.detached_waypoints(id),
                ));
            }
        }

        // Every fighter leaves on this look. Rebuild the remaining group
        // once even when the carrier and the whole front column leave.
        let ids: Vec<_> = released.iter().map(|&(id, ..)| id).collect();
        self.leave_groups(&ids);
        for (id, origin, target, resume, queue) in released {
            // Defer distant and building approaches so a whole army can use the combat
            // phase's parallel position searches.
            if !strategic
                && self.building(target).is_none()
                && self.issue_attack(player, id, target).is_ok()
            {
                if let Some(attacker) = self.combat.attackers.get_mut(&id) {
                    attacker.origin = Some(origin);
                    attacker.resume = Some(resume);
                }
            } else {
                self.arm_autonomous_attack(id, target, origin, Some(resume));
            }
            if !queue.pending.is_empty() {
                self.move_queues.insert(id, queue);
            }
            changed.push(id);
        }
    }
}

/// The squares of side `size` (spatial chunks or presence cells) that a tile
/// rectangle touches.
pub(super) fn look_chunks(bounds: TileRect, size: i32) -> impl Iterator<Item = ChunkCoord> {
    let (x0, y0) = (bounds.min.x.div_euclid(size), bounds.min.y.div_euclid(size));
    let (x1, y1) = (
        (bounds.max.x - 1).div_euclid(size),
        (bounds.max.y - 1).div_euclid(size),
    );
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| ChunkCoord { x, y }))
}
