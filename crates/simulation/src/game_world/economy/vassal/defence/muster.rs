//! A Castle's soldiers gather under its arrows, go out together by attack-move
//! when they are strong enough for the raid seen, and fall back together when
//! they no longer are. Soldiers sent one by one at one chosen enemy walked past
//! the front line and died before an army could form.
use super::super::*;
use crate::GameUnit;
use aoe_core::Formation;
use aoe_map::{LandBucket, RegionReachability};

/// Nearby field commanders are close enough to act as a local reserve.
const CALL_RADIUS: i32 = 32;
/// The gathering point, this far from the Castle's centre towards the raid.
const MUSTER_TILES: i32 = 5;
/// A soldier this close to the gathering point has joined the group.
pub(super) const GATHERED_TILES: i32 = 6;
/// Ground the Castle's arrows reach, from its centre.
pub(super) const COVER_TILES: i32 = 10;
/// A Captain this close to the point or the raid fights beside the group.
const JOIN_TILES: i32 = 16;
/// Enemy soldiers this close to the nearest man belong to the same raid: far
/// enough that a lone one in front does not hide the army behind him.
const RAID_TILES: i32 = 32;
/// How long a raid seen stays feared after it drops out of sight.
const RAID_MEMORY_SECONDS: u64 = 10;
/// A raid that walked on this far from where the group was sent redirects it.
const RAID_MOVED_TILES: i32 = 6;

/// The fewest who go out together, if the Vassal has that many.
const FEW_SOLDIERS: usize = 3;
/// A raid's strength this close to a gathering point stands on it.
const ON_POINT_TILES: i32 = 5;

/// Go out with five quarters of the raid's strength, or with three quarters
/// under the Castle, whose arrows make up the rest.
fn enough_to_go(own: u64, raid: u64, home: bool) -> bool {
    own * 4 >= raid * if home { 3 } else { 5 }
}

/// Turn back a half below that. The gap stops them flip-flopping.
fn too_weak(own: u64, raid: u64, home: bool) -> bool {
    own * 4 < raid * if home { 2 } else { 3 }
}

impl GameWorld {
    /// The Captains' strength estimate, at the hit points left.
    fn fighting_strength(&self, unit: &GameUnit) -> u64 {
        self.base_unit_stats(unit.player, unit.kind)
            .strength_at(unit.hp)
    }

    /// The strength of a Captain's soldiers in all, and of those close enough
    /// to the point or the raid to fight beside the group. The Captain is not
    /// counted: the estimate ignores what hits him and rates him alone above
    /// dozens of soldiers, so he was sent by himself against them.
    fn company_strength(
        &self,
        captain: EntityId,
        muster: TileCoord,
        raid: TileCoord,
    ) -> (u64, u64) {
        let captains = &self.economy.captains;
        captains.armies.get(&captain).map_or((0, 0), |army| {
            army.members
                .iter()
                .filter(|m| !captains.manual.contains_key(m))
                .filter_map(|&id| self.unit(id))
                .filter(|u| u.hp > 0)
                .fold((0, 0), |(all, near), u| {
                    let strength = self.fighting_strength(&u);
                    let close = within(muster, u.position, JOIN_TILES)
                        || within(raid, u.position, JOIN_TILES);
                    (all + strength, near + if close { strength } else { 0 })
                })
        })
    }

    /// One of eight points beside the Castle: the raid's side if soldiers can
    /// walk there from a door, else the nearest side they can.
    pub(super) fn vassal_muster_point(
        &self,
        player: PlayerId,
        castle: EntityId,
        center: TileCoord,
        raid: TileCoord,
    ) -> TileCoord {
        const SIDES: [(i32, i32); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let (dx, dy) = (raid.x - center.x, raid.y - center.y);
        let long = dx.abs().max(dy.abs()).max(1);
        let side = |d: i32| if 2 * d.abs() >= long { d.signum() } else { 0 };
        let toward = (side(dx), side(dy));
        let first = SIDES.iter().position(|&s| s == toward).unwrap_or(2);
        [0, 1, 7, 2, 6, 3, 5, 4]
            .into_iter()
            .filter_map(|turn| {
                let (x, y) = SIDES[(first + turn) % 8];
                let ideal =
                    TileCoord::new(center.x + x * MUSTER_TILES, center.y + y * MUSTER_TILES);
                self.passable_near(ideal)
            })
            .find(|&point| self.open_to_a_door(player, castle, point))
            .unwrap_or(TileCoord::new(center.x, center.y + 4))
    }

    fn passable_near(&self, ideal: TileCoord) -> Option<TileCoord> {
        (0..=3)
            .flat_map(|ring: i32| {
                (-ring..=ring).flat_map(move |y| {
                    (-ring..=ring)
                        .filter(move |x| x.abs().max(y.abs()) == ring)
                        .map(move |x| TileCoord::new(ideal.x + x, ideal.y + y))
                })
            })
            .find(|&tile| self.tile_passable(tile))
    }

    /// Not a pocket walled off from the Castle. What the region layer cannot
    /// decide counts as open.
    fn open_to_a_door(&self, player: PlayerId, castle: EntityId, point: TileCoord) -> bool {
        let Some(footprint) = self.economy.buildings.get(&castle).map(|b| b.footprint) else {
            return true;
        };
        LandBucket::for_radius(UnitKind::Militia.collision_radius()).is_none_or(|bucket| {
            crate::game_world::economy::placement::perimeter(footprint)
                .into_iter()
                .filter(|&door| self.tile_passable(door))
                .any(|door| {
                    !matches!(
                        self.land_reachable_bounded(player, bucket, door, point),
                        Ok(RegionReachability::Unreachable)
                    )
                })
        })
    }

    /// What an enemy adds to a raid: soldiers and Kings by the estimate, a
    /// Captain three eighths of it, about twenty Militia when unhurt. Monks
    /// and other officers add nothing.
    fn raider_strength(&self, unit: &GameUnit) -> u64 {
        match unit.kind {
            UnitKind::Captain => self.fighting_strength(unit) * 3 / 8,
            UnitKind::King => self.fighting_strength(unit),
            kind if self.soldier_role(unit.player, kind).is_some() => self.fighting_strength(unit),
            _ => 0,
        }
    }

    /// The enemy soldiers around `tile`: their strength in all, under the
    /// Castle's arrows and on the gathering point.
    fn raid_strength(
        &self,
        player: PlayerId,
        tile: TileCoord,
        center: TileCoord,
        point: TileCoord,
    ) -> (u64, u64, u64) {
        let around = TileRect::from_xywh(
            tile.x - RAID_TILES,
            tile.y - RAID_TILES,
            2 * RAID_TILES + 1,
            2 * RAID_TILES + 1,
        );
        let (mut all, mut covered, mut on_point) = (0, 0, 0);
        self.visit_units_in_rect(around, |u| {
            if u.hp > 0
                && !self.is_deserter(u.id)
                && self.is_enemy(player, u.player)
                && within(tile, u.position, RAID_TILES)
                && self.unit_visible_to(player, u.id)
                && !self.spy_hidden(u.id)
            {
                let strength = self.raider_strength(u);
                all += strength;
                if within(center, u.position, COVER_TILES) {
                    covered += strength;
                }
                if within(point, u.position, ON_POINT_TILES) {
                    on_point += strength;
                }
            }
        });
        (all, covered, on_point)
    }

    /// Judge the raid, then keep the soldiers gathered, send them or bring
    /// them back, and call the Captains by the same judgement.
    pub(super) fn vassal_answer_raid(
        &mut self,
        id: EntityId,
        enemy: EntityId,
        raid_at: WorldPosition,
        changed: &mut Vec<EntityId>,
    ) {
        let d = &self.economy.vassals.domains[&id];
        let (player, center, castle, out_to) = (d.player, d.center, d.castle, d.sortie_to);
        let soldiers: Vec<_> = d.soldiers.iter().filter_map(|&s| self.unit(s)).collect();
        let tile = raid_at.tile_floor();
        let usual = self.vassal_muster_point(player, castle, center, tile);
        if !self.vassal_can_walk(player, usual, enemy, raid_at) {
            self.vassal_shoot_across(id, enemy, usual, changed);
            return;
        }
        let building = self.building(enemy).is_some();
        let (mut raid, covered, on_point) = self.raid_strength(player, tile, center, usual);
        // A probe at the Castle does not hide the army the group went out to.
        if let Some(to) = out_to {
            raid = raid.max(self.raid_strength(player, to.tile_floor(), center, usual).0);
        }
        // Home is where the raid's strength is, not its nearest man.
        let home = if raid == 0 {
            within(center, raid_at, COVER_TILES)
        } else {
            covered * 2 >= raid
        };
        // Do not gather where the raid already stands.
        let muster = if home && raid != 0 && on_point * 2 >= raid {
            let behind = TileCoord::new(2 * center.x - tile.x, 2 * center.y - tile.y);
            self.vassal_muster_point(player, castle, center, behind)
        } else {
            usual
        };
        // Going out is judged against the worst seen lately; turning back only
        // against what is there, or a group winning its fight would leave it.
        let (kept, seen) = self.economy.vassals.domains[&id].raid_seen;
        let memory = RAID_MEMORY_SECONDS * u64::from(self.config.tick_hz);
        let kept = if self.tick.0.saturating_sub(seen) <= memory {
            kept
        } else {
            0
        };
        let feared = raid.max(kept);
        if raid >= kept
            && let Some(d) = self.economy.vassals.domains.get_mut(&id)
        {
            d.raid_seen = (raid, self.tick.0);
        }

        // Captains already on this call, and those who could answer it.
        let recalls = &self.economy.vassals.recalls;
        let called: Vec<_> = recalls
            .iter()
            .filter(|(_, r)| r.vassal == id)
            .map(|(&g, _)| g)
            .collect();
        let free: Vec<_> = if self.vision.human_seats.contains(&player) {
            Vec::new()
        } else {
            self.economy
                .captains
                .armies
                .keys()
                .copied()
                .filter(|g| {
                    !recalls.contains_key(g)
                        && !self.embarked(*g)
                        && self.unit(*g).is_some_and(|u| {
                            u.player == player
                                && u.hp > 0
                                && within(center, u.position, CALL_RADIUS)
                                && self.general_of(u.id).is_none()
                                && !self.captain_has_owner_order(u)
                                && self.vassal_help_reachable(&u, raid_at)
                        })
                })
                .collect()
        };
        let (mut all, mut near) = (0, 0);
        for &g in called.iter().chain(&free) {
            let (whole, close) = self.company_strength(g, muster, raid_at.tile_floor());
            all += whole;
            near += close;
        }
        let own: u64 = soldiers.iter().map(|u| self.fighting_strength(u)).sum();

        let d = &self.economy.vassals.domains[&id];
        let wiped_out = d.sortie.is_empty();
        let was_out = d.sortie_to.is_some();
        let mut sortie = d.sortie.clone();
        // Only the point counts: soldiers still beside the raid after falling
        // back would be summed with those waiting and sent in again.
        let ready = |u: &GameUnit| within(muster, u.position, GATHERED_TILES);
        let strength_of = |world: &Self, list: &IdList| -> u64 {
            list.iter()
                .filter_map(|&s| world.unit(s))
                .map(|u| world.fighting_strength(&u))
                .sum()
        };
        // Nobody goes alone, and strength cannot judge a building: ask for
        // numbers. A soldier with no way to the point is not waited for.
        let able = soldiers
            .iter()
            .filter(|u| self.movement_failure(u.id).is_none())
            .count();
        let needed = if building {
            able / 2 + 1
        } else {
            FEW_SOLDIERS.min(able)
        };
        let mut retreat = Vec::new();
        if was_out && !sortie.is_empty() {
            if too_weak(strength_of(self, &sortie) + near, raid, home) {
                retreat = sortie.iter().copied().collect();
                sortie.clear();
            } else if home || sortie.len() < needed {
                // Those waiting join them, but only several together.
                let fresh: Vec<_> = soldiers
                    .iter()
                    .filter(|u| !sortie.contains(&u.id) && ready(u))
                    .map(|u| u.id)
                    .collect();
                if fresh.len() >= needed {
                    sortie.extend(fresh);
                }
            }
        } else {
            sortie = soldiers.iter().filter(|u| ready(u)).map(|u| u.id).collect();
            if sortie.len() < needed
                || !enough_to_go(strength_of(self, &sortie) + near, feared, home)
            {
                sortie.clear();
            }
        }

        // A group all dead leaves no destination for the next one.
        let previous = self.economy.vassals.domains[&id]
            .sortie_to
            .filter(|_| !wiped_out);
        let redirected =
            previous.is_none_or(|to| !within(to.tile_floor(), raid_at, RAID_MOVED_TILES));
        if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
            d.sortie = sortie.clone();
            d.sortie_to = if sortie.is_empty() {
                None
            } else if redirected {
                Some(raid_at)
            } else {
                previous
            };
        }
        // Captains who need the soldiers go to the point, then out and back
        // with them. Those strong enough alone, or with no soldier to wait
        // for, go straight to the raid.
        let wait = sortie.is_empty()
            && (!retreat.is_empty() || able > 0 && !enough_to_go(all, feared, home));
        let goal = match WorldPosition::from_tile_center(muster) {
            Ok(point) if wait => point,
            _ => raid_at,
        };
        if !retreat.is_empty() {
            self.record_vassal_decision();
            if home && let Ok(point) = WorldPosition::from_tile_center(muster) {
                // Each to the point itself: a formation's far places would
                // read as strayed, and be attack-moved back into the raid.
                for &id in &retreat {
                    let _ = self.issue_move(id, point);
                }
            } else {
                self.move_together(player, &retreat, muster, false);
            }
        }
        if !called.is_empty() && too_weak(own + all, raid, home) {
            self.finish_vassal_recall(id);
        } else {
            if enough_to_go(own + all, feared, home) {
                for g in free {
                    self.call_captain(id, g, goal);
                }
            }
            self.follow_vassal_threat(id, goal);
        }
        self.send_sortie(player, &sortie, enemy, raid_at, redirected);
        for u in &soldiers {
            changed.push(u.id);
            if !sortie.contains(&u.id) && !retreat.contains(&u.id) {
                self.hold_at_muster(u.id, center, muster, home);
            }
        }
    }

    fn call_captain(&mut self, id: EntityId, g: EntityId, goal: WorldPosition) {
        let Some(a) = self.economy.captains.armies.get(&g) else {
            return;
        };
        let Some(u) = self.unit(g) else {
            return;
        };
        let saved = Recall {
            vassal: id,
            destination: a.destination,
            position: u.position,
            movement: self.movement_order(g).map(|o| o.destination),
            solo: a.solo,
            called: goal,
        };
        self.economy.vassals.returns.remove(&g);
        self.record_vassal_decision();
        self.captain_march(g, goal);
        self.economy.vassals.recalls.insert(g, saved);
    }

    /// Send those of the group who are not already fighting or on the way.
    fn send_sortie(
        &mut self,
        player: PlayerId,
        sortie: &IdList,
        enemy: EntityId,
        raid_at: WorldPosition,
        redirected: bool,
    ) {
        let building = self.building(enemy).is_some();
        let (mut march, mut strike) = (Vec::new(), Vec::new());
        for u in sortie.iter().filter_map(|&s| self.unit(s)) {
            if u.attack_target.is_some() {
                continue;
            }
            let idle = u.task == UnitTask::Idle
                && !u.moving
                && !u.planning
                && !self.combat.resuming.contains_key(&u.id);
            // A tower or a ram's house is no unit an attack-move always takes.
            if idle && building && within(raid_at.tile_floor(), u.position, 4) {
                strike.push(u.id);
            } else if redirected || (idle && !within(raid_at.tile_floor(), u.position, 2)) {
                march.push(u.id);
            }
        }
        for soldier in strike {
            self.record_vassal_decision();
            let _ = self.issue_attack_in_combat_phase(player, soldier, enemy);
        }
        if !march.is_empty() {
            self.record_vassal_decision();
            self.move_together(player, &march, raid_at.tile_floor(), true);
        }
    }

    fn move_together(&mut self, player: PlayerId, ids: &[EntityId], to: TileCoord, attack: bool) {
        let Ok(to) = WorldPosition::from_tile_center(to) else {
            return;
        };
        if self
            .issue_formation_move(player, ids, Formation::Line, to, false, attack)
            .is_err()
        {
            // One who cannot join a group still goes.
            for &id in ids {
                if attack {
                    let _ = self.issue_attack_move(id, to);
                } else {
                    let _ = self.issue_move(id, to);
                }
            }
        }
    }
}
