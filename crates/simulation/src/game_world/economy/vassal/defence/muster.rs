//! A Castle's soldiers gather under its arrows, go out together by attack-move
//! when they are strong enough for the raid seen, and fall back together when
//! they no longer are. Soldiers sent one by one at one chosen enemy walked past
//! the front line and died before an army could form.
use super::super::*;
use crate::GameUnit;
use aoe_core::Formation;

/// Nearby field commanders are close enough to act as a local reserve.
const CALL_RADIUS: i32 = 32;
/// The gathering point, this far from the Castle's centre towards the raid.
const MUSTER_TILES: i32 = 5;
/// A soldier this close to the gathering point has joined the group.
const GATHERED_TILES: i32 = 6;
/// Ground the Castle's arrows reach, from its centre.
const COVER_TILES: i32 = 10;
/// A waiting soldier follows an enemy no further than this from the point.
const LEASH_TILES: i32 = 10;
/// A Captain this close to the point or the raid fights beside the group.
const JOIN_TILES: i32 = 16;
/// Enemy soldiers this close to the nearest one belong to the same raid.
const RAID_TILES: i32 = 16;
/// A raid that walked on this far from where the group was sent redirects it.
const RAID_MOVED_TILES: i32 = 6;

/// Against villagers, who add nothing to a raid's strength.
const FEW_SOLDIERS: usize = 3;

/// Go out with five quarters of the raid's strength.
fn enough_to_go(own: u64, raid: u64) -> bool {
    own * 4 >= raid * 5
}

/// Turn back below three quarters of it. The gap stops them flip-flopping.
fn too_weak(own: u64, raid: u64) -> bool {
    own * 4 < raid * 3
}

impl GameWorld {
    /// The Captains' strength estimate, at the hit points left.
    fn fighting_strength(&self, unit: &GameUnit) -> u64 {
        self.base_unit_stats(unit.player, unit.kind)
            .strength_at(unit.hp)
    }

    fn company_strength(&self, captain: EntityId) -> u64 {
        let captains = &self.economy.captains;
        captains.armies.get(&captain).map_or(0, |army| {
            army.members
                .iter()
                .filter(|m| !captains.manual.contains_key(m))
                .chain(std::iter::once(&captain))
                .filter_map(|&id| self.unit(id))
                .filter(|u| u.hp > 0)
                .map(|u| self.fighting_strength(&u))
                .sum()
        })
    }

    /// Whether the Castle, or something under its arrows, is being attacked.
    /// A building shooting from outside their reach is a march like any other:
    /// it does not draw them out of the Castle one at a time.
    fn vassal_raid_at_home(
        &self,
        id: EntityId,
        raid: WorldPosition,
        building: bool,
        units: &[GameUnit],
    ) -> bool {
        let d = &self.economy.vassals.domains[&id];
        if within(d.center, raid, COVER_TILES) {
            return true;
        }
        if building {
            return false;
        }
        let window = u64::from(self.config.tick_hz) * 5 + PASS_TICKS;
        let enemy = |hit: &crate::HitRecord| {
            self.tick.0.saturating_sub(hit.tick.0) <= window
                && self
                    .unit(hit.attacker)
                    .map(|u| u.player)
                    .or_else(|| self.building(hit.attacker).map(|b| b.player))
                    .is_some_and(|other| self.is_enemy(d.player, other))
        };
        let covered = |tile: TileCoord| {
            (tile.x - d.center.x).abs().max((tile.y - d.center.y).abs()) <= COVER_TILES
        };
        std::iter::once(d.castle)
            .chain(
                d.plan
                    .iter()
                    .filter(|site| covered(site.tile))
                    .filter_map(|site| self.building_at(site.tile)),
            )
            .filter_map(|b| self.economy.buildings.get(&b))
            .any(|b| b.player == d.player && b.last_hit.as_ref().is_some_and(enemy))
            || units.iter().any(|u| {
                u.player == d.player
                    && within(d.center, u.position, COVER_TILES)
                    && u.last_hit.as_ref().is_some_and(enemy)
            })
    }

    /// One of eight points beside the Castle, on the raid's side.
    fn vassal_muster_point(&self, center: TileCoord, raid: TileCoord) -> TileCoord {
        let (dx, dy) = (raid.x - center.x, raid.y - center.y);
        let long = dx.abs().max(dy.abs()).max(1);
        let side = |d: i32| if 2 * d.abs() >= long { d.signum() } else { 0 };
        let ideal = TileCoord::new(
            center.x + side(dx) * MUSTER_TILES,
            center.y + side(dy) * MUSTER_TILES,
        );
        (0..=3)
            .flat_map(|ring: i32| {
                (-ring..=ring).flat_map(move |y| {
                    (-ring..=ring)
                        .filter(move |x| x.abs().max(y.abs()) == ring)
                        .map(move |x| TileCoord::new(ideal.x + x, ideal.y + y))
                })
            })
            .find(|&tile| self.tile_passable(tile))
            .unwrap_or(TileCoord::new(center.x, center.y + 4))
    }

    /// Judge the raid, then keep the soldiers gathered, send them or bring
    /// them back, and call the Captains by the same judgement.
    pub(super) fn vassal_answer_raid(
        &mut self,
        id: EntityId,
        enemy: EntityId,
        raid_at: WorldPosition,
        units: &[GameUnit],
        changed: &mut Vec<EntityId>,
    ) {
        let d = &self.economy.vassals.domains[&id];
        let (player, center) = (d.player, d.center);
        let soldiers: Vec<_> = d.soldiers.iter().filter_map(|&s| self.unit(s)).collect();
        let muster = self.vassal_muster_point(center, raid_at.tile_floor());
        let building = self.building(enemy).is_some();
        let home = self.vassal_raid_at_home(id, raid_at, building, units);
        // The raid may stand half outside the domain's own ground.
        let tile = raid_at.tile_floor();
        let around = TileRect::from_xywh(
            tile.x - RAID_TILES,
            tile.y - RAID_TILES,
            2 * RAID_TILES + 1,
            2 * RAID_TILES + 1,
        );
        let raid: u64 = self
            .query(around)
            .0
            .iter()
            .filter(|u| {
                u.hp > 0
                    && self.is_enemy(player, u.player)
                    && self.soldier_role(u.player, u.kind).is_some()
                    && within(raid_at.tile_floor(), u.position, RAID_TILES)
                    && self.unit_visible_to(player, u.id)
                    && !self.spy_hidden(u.id)
            })
            .map(|u| self.fighting_strength(u))
            .sum();

        // Captains already on this call, and those who could answer it.
        let recalls = &self.economy.vassals.recalls;
        let called: Vec<_> = recalls
            .iter()
            .filter(|(_, r)| r.vassal == id)
            .map(|(&g, _)| g)
            .collect();
        let free: Vec<_> = self
            .economy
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
                            && !self.captain_has_owner_order(u)
                            && self.vassal_help_reachable(&u, raid_at)
                    })
            })
            .collect();
        let (mut all, mut near) = (0, 0);
        for &g in called.iter().chain(&free) {
            let strength = self.company_strength(g);
            all += strength;
            if self.unit(g).is_some_and(|u| {
                within(muster, u.position, JOIN_TILES)
                    || within(raid_at.tile_floor(), u.position, JOIN_TILES)
            }) {
                near += strength;
            }
        }
        let own: u64 = soldiers.iter().map(|u| self.fighting_strength(u)).sum();

        if !home && !called.is_empty() && too_weak(own + all, raid) {
            self.finish_vassal_recall(id);
        } else if home || enough_to_go(own + all, raid) {
            for g in free {
                self.call_captain(id, g, raid_at);
            }
        }

        let d = &self.economy.vassals.domains[&id];
        let was_out = d.sortie_to.is_some();
        let mut sortie = d.sortie.clone();
        let ready = |u: &GameUnit| {
            within(muster, u.position, GATHERED_TILES)
                || within(raid_at.tile_floor(), u.position, GATHERED_TILES)
        };
        let strength_of = |world: &Self, list: &IdList| -> u64 {
            list.iter()
                .filter_map(|&s| world.unit(s))
                .map(|u| world.fighting_strength(&u))
                .sum()
        };
        // Strength cannot judge a building or villagers: ask for numbers. A
        // soldier with no way to the point is not waited for.
        let able = soldiers
            .iter()
            .filter(|u| self.movement_failure(u.id).is_none())
            .count();
        let needed = if building {
            able / 2 + 1
        } else if raid == 0 {
            FEW_SOLDIERS.min(able)
        } else {
            0
        };
        let mut retreat = Vec::new();
        if was_out && !sortie.is_empty() {
            if !home && too_weak(strength_of(self, &sortie) + near, raid) {
                retreat = sortie.iter().copied().collect();
                sortie.clear();
            } else if home {
                sortie.extend(soldiers.iter().filter(|u| ready(u)).map(|u| u.id));
            }
        } else {
            sortie = soldiers.iter().filter(|u| ready(u)).map(|u| u.id).collect();
            if !home
                && (sortie.len() < needed || !enough_to_go(strength_of(self, &sortie) + near, raid))
            {
                sortie.clear();
            }
        }

        let previous = self.economy.vassals.domains[&id].sortie_to;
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
        if !retreat.is_empty() {
            self.record_vassal_decision();
            self.move_together(player, &retreat, muster, false);
        }
        self.send_sortie(player, &sortie, enemy, raid_at, redirected);
        for u in &soldiers {
            changed.push(u.id);
            if !sortie.contains(&u.id) && !retreat.contains(&u.id) {
                self.hold_at_muster(u.id, center, muster, home);
            }
        }
    }

    fn call_captain(&mut self, id: EntityId, g: EntityId, raid_at: WorldPosition) {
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
            called: raid_at,
        };
        self.economy.vassals.returns.remove(&g);
        self.record_vassal_decision();
        self.captain_march(g, raid_at);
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

    /// Walk to the point and stay. A soldier fights whatever comes to him
    /// there, but is not drawn out after it one man at a time. With the raid at
    /// home he goes by attack-move, to answer whoever shoots him on the way.
    fn hold_at_muster(
        &mut self,
        soldier: EntityId,
        center: TileCoord,
        muster: TileCoord,
        home: bool,
    ) {
        let Some(u) = self.unit(soldier) else {
            return;
        };
        // Already on the way there, perhaps with the group falling back.
        let coming = (u.moving || u.planning)
            && self
                .movement_goal(soldier)
                .is_some_and(|goal| within(muster, goal, GATHERED_TILES))
            && (!home || self.offensive_continuation(soldier).is_some());
        let leave = match u.attack_target {
            Some(target) => self.unit(target).is_some_and(|t| {
                !within(muster, t.position, LEASH_TILES) && !within(center, t.position, COVER_TILES)
            }),
            None => !coming && !within(muster, u.position, GATHERED_TILES - 2),
        };
        if leave && let Ok(to) = WorldPosition::from_tile_center(muster) {
            self.record_vassal_decision();
            // One being called off a chase must not pick it up again.
            if home && u.attack_target.is_none() {
                let _ = self.issue_attack_move(soldier, to);
            } else {
                let _ = self.issue_move(soldier, to);
            }
        }
    }

    /// No raid: a wolf after our people is hunted, and whoever went out or
    /// strayed comes home.
    pub(super) fn vassal_stand_down(
        &mut self,
        id: EntityId,
        wolf: Option<EntityId>,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        let (player, center) = (d.player, d.center);
        let soldiers: Vec<_> = d.soldiers.iter().copied().collect();
        let sortie = std::mem::take(&mut d.sortie);
        d.sortie_to = None;
        let home = WorldPosition::from_tile_center(TileCoord::new(center.x, center.y + 4));
        for soldier in soldiers {
            changed.push(soldier);
            if let Some(wolf) = wolf {
                self.record_vassal_decision();
                let _ = self.issue_attack_in_combat_phase(player, soldier, wolf);
            } else if self.unit(soldier).is_some_and(|u| {
                sortie.contains(&soldier)
                    || u.task == UnitTask::Attacking
                    || !self.vassal_owns(id, u.position)
            }) && let Ok(to) = home
                && (self
                    .unit(soldier)
                    .is_some_and(|u| u.attack_target.is_some())
                    || !self.moving_towards(soldier, to))
            {
                self.record_vassal_decision();
                let _ = self.issue_move(soldier, to);
            }
        }
    }
}
