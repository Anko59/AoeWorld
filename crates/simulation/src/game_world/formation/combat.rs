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
        let mut fronts = Fronts::default();
        for leader in leaders {
            self.engage_group(leader, changed, &mut fronts);
        }
        self.route_metrics.sector_looks += fronts.picks.len() as u64;
        self.route_metrics.sector_support += fronts.reused;
        self.advance_resumes(changed);
    }

    fn engage_group(&mut self, leader: EntityId, changed: &mut Vec<EntityId>, fronts: &mut Fronts) {
        let Some(group) = self.formations.get(&leader) else {
            return;
        };
        let player = self.units[self.lookup[&leader]].state.player;
        let strategic = group.breach.is_none()
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&player)
            && group.members.iter().all(|member| {
                self.lookup.get(&member.id).is_some_and(|&index| {
                    let u = &self.units[index].state;
                    !u.kind.is_naval() && !self.watched_tile(u.position.tile_floor())
                })
            });
        // One scan per second on the march. The separate clash step still
        // handles sudden encounters before movement.
        if strategic
            && !((self.tick.0 + u64::from(leader.0)) / self.config.ticks(ENGAGE_CADENCE))
                .is_multiple_of(5)
        {
            return;
        }
        if group.breach.is_none() && !self.group_enemy_within_look(group, player) {
            return;
        }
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
                if self.combat.chased.binary_search(&id).is_err() {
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

    /// After a breach keep advancing toward visible defenders on the
    /// march, but resume raiding as soon as the way ahead is clear.
    fn defenders_ahead(
        &self,
        player: PlayerId,
        from: WorldPosition,
        destination: WorldPosition,
        units: &mut Contacts,
    ) -> bool {
        let tile = from.tile_floor();
        let r = LOOK_MARGIN_TILES;
        let area = TileRect::from_xywh(tile.x - r, tile.y - r, 2 * r + 1, 2 * r + 1)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        let remaining = Goal::Unit(from, 0).distance_squared(destination);
        look_chunks(area, SPATIAL_CHUNK_TILES).any(|chunk| {
            let (cells, contacts) = units
                .entry(chunk)
                .or_insert_with(|| self.formation_unit_contacts(player, chunk));
            *cells & cell_mask(chunk, area) != 0
                && contacts.iter().any(|&(_, goal)| {
                    goal.distance_squared(from)
                        <= (i64::from(r) * i64::from(FIXED_SUBUNITS_PER_TILE)).pow(2)
                        && goal.distance_squared(destination) < remaining
                })
        })
    }

    fn reachable_group_contact(
        &self,
        id: EntityId,
        contacts: &mut Vec<(bool, i64, EntityId)>,
    ) -> Option<EntityId> {
        let &(_, _, first) = contacts.iter().min()?;
        if self.attack_spot_free(id, first) {
            return Some(first);
        }
        contacts.sort_unstable();
        contacts.dedup();
        contacts
            .iter()
            .map(|&(_, _, enemy)| enemy)
            .find(|&enemy| enemy != first && self.attack_spot_free(id, enemy))
            .or_else(|| {
                contacts
                    .iter()
                    .map(|&(_, _, target)| target)
                    .find(|target| self.lookup.contains_key(target))
                    .and_then(|target| self.blocked_contact_target(id, target))
            })
    }

    /// Every visible living enemy unit in `chunk`; none at all is read where
    /// the presence summary shows no other player.
    /// Whether any other player's unit or building stands in a chunk within
    /// `LOOK_MARGIN_TILES` of a member: with none, the look would find
    /// nothing, so a group far from everyone skips it (#1524 W1 slice 3).
    fn group_enemy_within_look(&self, group: &Group, player: PlayerId) -> bool {
        let tiles = group
            .members
            .iter()
            .filter_map(|m| self.lookup.get(&m.id))
            .map(|&index| self.units[index].state.position.tile_floor());
        let (mut lo, mut hi) = (
            TileCoord::new(i32::MAX, i32::MAX),
            TileCoord::new(i32::MIN, i32::MIN),
        );
        for tile in tiles {
            (lo.x, lo.y) = (lo.x.min(tile.x), lo.y.min(tile.y));
            (hi.x, hi.y) = (hi.x.max(tile.x), hi.y.max(tile.y));
        }
        if lo.x > hi.x {
            return false;
        }
        let size = aoe_core::SPATIAL_CHUNK_TILES;
        let chunk = |v: i32| v.div_euclid(size);
        let (x0, x1) = (
            chunk(lo.x - LOOK_MARGIN_TILES),
            chunk(hi.x + LOOK_MARGIN_TILES),
        );
        let (y0, y1) = (
            chunk(lo.y - LOOK_MARGIN_TILES),
            chunk(hi.y + LOOK_MARGIN_TILES),
        );
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                let chunk = ChunkCoord { x, y };
                self.enemies_present(&self.chunks.presence, chunk, player)
                    || self.vision.building_chunks.others(chunk, player)
            })
        })
    }

    fn formation_unit_contacts(
        &self,
        player: PlayerId,
        chunk: ChunkCoord,
    ) -> (u16, Vec<(EntityId, Goal)>) {
        let mut out = (0, Vec::new());
        if !self.enemies_present(&self.chunks.presence, chunk, player) {
            return out;
        }
        let Some(ids) = self.chunks.get(&chunk) else {
            return out;
        };
        for &id in ids {
            if self.lookup.bucket_owner(id) == player {
                continue;
            }
            let unit = self.units[self.lookup[&id]].state;
            if unit.hp > 0
                && self.is_enemy(player, unit.player)
                && !self.embarked(id)
                && !self.spy_hidden(id)
                && self.unit_visible_to(player, id)
            {
                out.0 |= cell_bit(chunk, unit.position.tile_floor());
                out.1
                    .push((id, Goal::Unit(unit.position, unit.kind.collision_radius())));
            }
        }
        out
    }

    /// Visible enemy buildings with a tile in the 8-tile cell.
    fn formation_building_contacts(
        &self,
        player: PlayerId,
        cell: ChunkCoord,
    ) -> Vec<(bool, EntityId, Goal)> {
        let size = PRESENCE_CELL_TILES;
        let coarse =
            !self.vision.human_seats.is_empty() && !self.vision.human_seats.contains(&player);
        let rect = TileRect::from_xywh(cell.x * size, cell.y * size, size, size);
        if !self.enemy_buildings_near(rect, player) {
            return Vec::new();
        }
        let mut out = BTreeMap::new();
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let tile = TileCoord::new(x, y);
                let Some(id) = self.building_at_tile(tile) else {
                    continue;
                };
                if out.contains_key(&id) {
                    continue;
                }
                // A distant AI seat's sight is projected onto reports of
                // five-tile squares (`Scouts`), a disc that misses a house
                // beside the road its soldiers can plainly see; a soldier's
                // own sight (`sees`) judges its buildings instead.
                if let Some(b) = self
                    .building(id)
                    .filter(|b| self.is_enemy(player, b.player) && b.hp > 0)
                    && (coarse || self.visibility(player, tile) == TileVisibility::Visible)
                {
                    out.insert(
                        id,
                        (b.kind.is_obstacle_target(), Goal::Building(b.footprint)),
                    );
                }
            }
        }
        out.into_iter()
            .map(|(id, (obstacle, goal))| (obstacle, id, goal))
            .collect()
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
