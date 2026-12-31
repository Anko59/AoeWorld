//! Soldiers leave a realm that cannot feed them. The food the army went without
//! is counted; past a minute of the bill, soldiers walk away and make up for it.
//! A deserter keeps its owner's colour and nothing else: no census, population,
//! bill, sight, group or office, and no fight. It vanishes once no player sees
//! it, or at its deadline (`StoredUnit::next_hit_tick`, saved and retimed).
use super::{BuildingKind, UnitKind, UnitTask};
use crate::{Facing, GameWorld};
use aoe_core::{AlertKind, EntityId, PlayerId, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};

/// Hunger counts in eighths, and an unpaid food adds eight.
const HUNGER_PER_UNPAID_FOOD: u64 = 8;
/// A food paid while this many minutes of the bill stay in store makes up for
/// an unpaid one: food has come back.
const STOCKED_MINUTES: u32 = 3;
/// Food eaten as it arrives makes up for an eighth. So an army fed nine meals
/// in ten forgets its gaps, and one fed by half loses soldiers until it fits.
const HUNGER_PER_LEAN_FOOD: u64 = 1;
/// A store of this many minutes of the bill clears all hunger.
const FULL_STORE_MINUTES: u32 = 10;
/// Hunger that sends away one unit of bill (food a minute): three unpaid
/// food. The warning shrinks with the bill, so the gap between bill and
/// income halves about every 80 seconds.
const HUNGER_PER_DESERTER_FOOD: u64 = 3 * HUNGER_PER_UNPAID_FOOD;
/// A deserter nobody loses sight of is gone after this long.
const DESERTER_SECONDS: u64 = 60;
/// The heaviest bill of one soldier stays below half of this.
const HUNGER_SPARE: u64 = 64 * HUNGER_PER_UNPAID_FOOD;
/// World steps of the eight headings, in `Facing` order.
const HEADINGS: [(i32, i32); 8] = [
    (1, 1),
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, 1),
];
const FACINGS: [Facing; 8] = [
    Facing::South,
    Facing::SouthEast,
    Facing::East,
    Facing::NorthEast,
    Facing::North,
    Facing::NorthWest,
    Facing::West,
    Facing::SouthWest,
];

/// The warning: this much food may go unpaid before anybody leaves.
const fn grace(bill: u32) -> u64 {
    bill as u64 * HUNGER_PER_UNPAID_FOOD
}

/// Hunger never piles up far beyond the warning: nobody leaves all at once.
fn most_hunger(bill: u32) -> u64 {
    grace(bill) + (grace(bill) / 30).max(HUNGER_SPARE)
}

/// Hunger held against the bill of the army that is left. A count far beyond
/// any this rule leaves (a save from before it, or an army that has just
/// fallen) starts the warning afresh; a smaller excess sends nobody at once.
fn settled(hunger: u64, bill: u32) -> u64 {
    if hunger > 2 * most_hunger(bill) {
        0
    } else if hunger > most_hunger(bill) {
        grace(bill)
    } else {
        hunger
    }
}

/// The hunger after a meal of `paid` food that fell short by `unpaid` and left
/// `store` food, and whether this shortfall is the first since it was forgotten.
pub(super) fn after_meal(
    hunger: u64,
    paid: u32,
    unpaid: u32,
    store: u32,
    bill: u32,
) -> (u64, bool) {
    if unpaid == 0 && store >= bill.saturating_mul(FULL_STORE_MINUTES) {
        return (0, false);
    }
    let worth = if store >= bill.saturating_mul(STOCKED_MINUTES) {
        HUNGER_PER_UNPAID_FOOD
    } else {
        HUNGER_PER_LEAN_FOOD
    };
    let before = settled(hunger, bill).saturating_sub(u64::from(paid) * worth);
    let added = u64::from(unpaid) * HUNGER_PER_UNPAID_FOOD;
    let after = before.saturating_add(added).min(most_hunger(bill));
    (after, before == 0 && unpaid > 0)
}

/// Soldiers on foot or mounted. Kings, managers, villagers, ships, siege
/// engines, Monks, Spies, Engineers and Captains stay.
pub(crate) const fn can_desert(kind: UnitKind) -> bool {
    kind.needs_food_upkeep()
        && !kind.is_naval()
        && !kind.is_siege()
        && !matches!(
            kind,
            UnitKind::Captain | UnitKind::Monk | UnitKind::Spy | UnitKind::Engineer
        )
}

impl GameWorld {
    /// Whether this soldier has left its realm and is walking away.
    pub fn is_deserter(&self, id: EntityId) -> bool {
        self.economy.deserters.contains(&id)
    }

    pub(super) fn warn_of_hunger(&mut self, player: PlayerId) {
        // One warning while it is still in the report log: a store that runs
        // dry between deliveries must not repeat it every time.
        let told = self.hierarchy_alerts(player).is_some_and(|log| {
            let kept = 600 * u64::from(self.config.tick_hz);
            log.iter().any(|a| {
                a.kind == AlertKind::ArmyHungry && self.tick.0.saturating_sub(a.tick.0) < kept
            })
        });
        if told || !self.can_lose_soldiers(player) {
            return;
        }
        let Some(home) = self.realm_home(player) else {
            return;
        };
        self.raise_alert(
            player,
            AlertKind::ArmyHungry,
            None,
            None,
            (home.tile_floor(), None),
            "The food is gone. Soldiers who are not fed will start to leave in a minute."
                .to_owned(),
        );
    }

    /// Has the realm anyone who would leave? A fleet, siege or Monks alone
    /// neither desert nor are searched for.
    fn can_lose_soldiers(&self, player: PlayerId) -> bool {
        self.unit_census().get(&player).is_some_and(|row| {
            UnitKind::CODES
                .iter()
                .any(|&kind| row[kind as usize] > 0 && can_desert(kind))
        })
    }

    /// The middle of the realm's Town Centers, or else its King.
    fn realm_home(&self, player: PlayerId) -> Option<WorldPosition> {
        let half = i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE) / 2;
        let (mut x, mut y, mut n) = (0_i64, 0_i64, 0_i64);
        for b in self.player_buildings_of(player, BuildingKind::TownCenter) {
            x += i64::from(b.footprint.min.x + b.footprint.max.x) * half;
            y += i64::from(b.footprint.min.y + b.footprint.max.y) * half;
            n += 1;
        }
        if n > 0 {
            return Some(WorldPosition::new((x / n) as i32, (y / n) as i32));
        }
        let (king, _) = self.king(player)?;
        self.unit(king).map(|u| u.position)
    }

    /// Once a game second for each realm, on its own tick `phase`: a hungry
    /// realm loses soldiers, the newest first.
    pub(super) fn desert_hungry_soldiers(&mut self, phase: u64) {
        let hz = u64::from(self.config.tick_hz);
        let bills: Vec<_> = self
            .economy
            .players
            .iter()
            .filter(|&(player, p)| {
                u64::from(player.0) % hz == phase && p.stockpile.food == 0 && p.upkeep_hunger > 0
            })
            .map(|(&player, _)| (player, self.food_upkeep(player).0))
            .collect();
        for (player, bill) in bills {
            if let Some(state) = self.economy.players.get_mut(&player) {
                state.upkeep_hunger = settled(state.upkeep_hunger, bill);
            }
        }
        let mut due: BTreeMap<PlayerId, u64> = self
            .economy
            .players
            .iter()
            .filter(|&(player, p)| u64::from(player.0) % hz == phase && p.stockpile.food == 0)
            .filter_map(|(&player, p)| {
                let bill = self.food_upkeep(player).0;
                let over = p.upkeep_hunger.saturating_sub(grace(bill));
                (bill > 0 && over >= HUNGER_PER_DESERTER_FOOD && self.can_lose_soldiers(player))
                    .then_some((player, over / HUNGER_PER_DESERTER_FOOD))
            })
            .collect();
        if !due.is_empty() {
            self.desert_pass(&mut due);
        }
        // Whoever is still owed waits inside walls: turn them out to leave.
        for (player, weight) in due {
            self.turn_out_hungry(player, weight);
        }
    }

    /// Newest first, whatever he costs: what is owed adds up until it covers
    /// him, and nobody older or cheaper goes instead. A marching file sends its
    /// followers before its head, and only as many places open as have to leave.
    fn desert_pass(&mut self, due: &mut BTreeMap<PlayerId, u64>) {
        // Only the hungry realms' own units are read.
        let mut candidates: Vec<(PlayerId, EntityId, u32)> = Vec::new();
        for &player in due.keys() {
            let found = self
                .units
                .matching(player, |u| u.hp > 0 && can_desert(u.kind));
            let mut theirs: Vec<_> = found
                .into_iter()
                .filter_map(|at| {
                    let u = self.units[at].state;
                    (!self.is_deserter(u.id) && !self.embarked(u.id)).then_some((
                        player,
                        u.id,
                        u.kind.food_upkeep_weight(),
                    ))
                })
                .collect();
            // Each sends at least one man, so no more than these are read:
            // picked without sorting the whole army.
            let most = usize::try_from(due[&player]).unwrap_or(usize::MAX);
            if theirs.len() > most {
                theirs.select_nth_unstable_by_key(most, |&(_, id, _)| std::cmp::Reverse(id));
                theirs.truncate(most);
            }
            candidates.append(&mut theirs);
        }
        // Storage order differs after a load: the identity decides.
        candidates.sort_unstable_by_key(|&(player, id, _)| (player, std::cmp::Reverse(id)));
        let mut all = Vec::new();
        // Realms whose newest soldier is not covered yet.
        let mut waiting = BTreeSet::new();
        for (player, id, weight) in candidates {
            if due.is_empty() {
                break;
            }
            let weight = u64::from(weight.max(1));
            let owed = due.get(&player).map_or(0, |&left| left / weight);
            if waiting.contains(&player) {
                continue;
            }
            if owed == 0 {
                if due.contains_key(&player) {
                    waiting.insert(player);
                }
                continue;
            }
            let file = self.ranks.count(id) as usize;
            let mut leaving =
                self.deploy_followers(id, usize::try_from(owed).unwrap_or(file), false);
            if (leaving.len() as u64) < owed && self.ranks.count(id) == 0 {
                leaving.push(id);
            }
            all.extend_from_slice(&leaving);
            let gone = weight * leaving.len() as u64;
            if let Some(left) = due.get_mut(&player) {
                *left = left.saturating_sub(gone);
                if *left == 0 {
                    due.remove(&player);
                }
            }
            if let Some(state) = self.economy.players.get_mut(&player) {
                state.upkeep_hunger = state
                    .upkeep_hunger
                    .saturating_sub(gone * HUNGER_PER_DESERTER_FOOD);
            }
        }
        due.retain(|player, _| !waiting.contains(player));
        // Each marching group is rebuilt once, not once for every leaver.
        self.leave_groups(&all);
        for soldier in all {
            self.desert(soldier);
        }
    }

    fn turn_out_hungry(&mut self, player: PlayerId, mut weight: u64) {
        // Only this realm's buildings are read, not every garrison of the world.
        let shelters: Vec<_> = self
            .player_building_ids(player)
            .into_iter()
            .filter(|id| self.economy.occupied_garrisons.contains(id))
            .collect();
        // Newest first here too: whoever is not covered yet keeps the rest in.
        let mut inside: Vec<_> = shelters
            .iter()
            .filter_map(|&building| Some((building, self.building(building)?)))
            .flat_map(|(building, b)| {
                b.garrison
                    .iter()
                    .filter(|o| can_desert(o.unit.kind))
                    .map(|o| (o.unit.id, o.unit.kind.food_upkeep_weight(), building))
                    .collect::<Vec<_>>()
            })
            .collect();
        inside.sort_unstable_by_key(|&(id, ..)| std::cmp::Reverse(id));
        let mut leaving = BTreeMap::<EntityId, BTreeSet<EntityId>>::new();
        for (id, w, building) in inside {
            let w = u64::from(w.max(1));
            if w > weight {
                break;
            }
            weight -= w;
            leaving.entry(building).or_default().insert(id);
        }
        for (building, ids) in leaving {
            self.release_matching(building, |o| ids.contains(&o.unit.id), false);
        }
    }

    /// Takes a soldier out of every plan of its realm and sends it off.
    fn desert(&mut self, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = self.units[index].state;
        let heading = self.realm_home(unit.player).map_or(unit.facing, |home| {
            let (dx, dy) = (unit.position.x - home.x, unit.position.y - home.y);
            let spread = crate::game_world::facing::first(id);
            crate::game_world::facing::facing_for(i64::from(dx), i64::from(dy), spread)
        });
        self.release_from_service(id);
        self.enter_desertion(id, heading);
        let until = self.tick.0 + DESERTER_SECONDS * u64::from(self.config.tick_hz);
        if let Some(&index) = self.lookup.get(&id) {
            self.units[index].next_hit_tick = until;
        }
        self.economy.soldiers_deserted += 1;
    }

    /// Groups, Captains, Vassals, offices and shelter orders let go of it.
    fn release_from_service(&mut self, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = self.units[index].state;
        self.forget_captain(id);
        self.forget_vassal_unit(id);
        self.forget_steward_worker(id);
        self.forget_foundation_worker(unit);
        self.forget_order_demand(id);
        self.cancel_garrison_order(id);
        // Before its orders stop: that would end the voyage of everyone.
        for journey in self.economy.transport_journeys.values_mut() {
            journey.passengers.retain(|&passenger| passenger != id);
        }
        self.release_held_attacker(id, &mut Vec::new());
        if self.economy.rangers.crewed.contains_key(&id) {
            self.release_ranger_scouts(unit.player, &[id]);
            self.economy.rangers.released.remove(&id);
        }
        self.move_queues.remove(&id);
        if let Some(&index) = self.lookup.get(&id) {
            self.stop_unit_orders(index);
        }
    }

    /// The realm stops counting it. Also how a saved deserter comes back.
    pub(crate) fn enter_desertion(&mut self, id: EntityId, heading: Facing) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = self.units[index].state;
        if !self.economy.deserters.insert(id) {
            return;
        }
        self.units[index].deserting = true;
        self.change_unit_census(unit.player, Some(unit.kind), None, 1);
        if let Some(state) = self.economy.players.get_mut(&unit.player) {
            state.population_used = state.population_used.saturating_sub(1);
        }
        let bucket = self.units[index].bucket;
        self.chunks.presence.remove(bucket, unit.player);
        self.update_observer(id, None);
        self.combat.attackers.remove(&id);
        self.combat.healers.remove(&id);
        self.combat.healing.remove(id);
        self.combat.seekers.remove(&id);
        self.combat.crowds.remove(&id);
        self.combat.quiet.leave(id);
        let state = &mut self.units[index].state;
        state.task = UnitTask::Deserting;
        state.facing = heading;
        state.sergeant = false;
        state.auto_scout = false;
        state.attack_target = None;
        state.stance = aoe_core::CombatStance::NoAttack;
        // Off the ground for everyone else, like a passenger: nothing he walks
        // through is blocked by him, and no gate waits for him.
        self.untrack_unit_at(id, unit.position);
        self.wake_player_training(unit.player);
    }

    pub(crate) fn restore_deserter(&mut self, id: EntityId, heading: Facing) {
        self.enter_desertion(id, heading);
    }

    pub(crate) fn return_deserter(&mut self, id: EntityId, at: WorldPosition) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let state = &mut self.units[index].state;
        (state.position, state.previous_position) = (at, at);
        let chunk = aoe_core::ChunkCoord::from_position(at);
        if self.units[index].bucket != chunk {
            self.move_bucket(index, chunk);
        }
    }

    /// Walks every deserter a step, in identity order; no route is searched.
    pub(super) fn advance_deserters(&mut self, changed: &mut Vec<EntityId>) {
        if self.economy.deserters.is_empty() {
            return;
        }
        let hz = u64::from(self.config.tick_hz);
        let ids: Vec<_> = self.economy.deserters.iter().copied().collect();
        for id in ids {
            let Some(&index) = self.lookup.get(&id) else {
                self.economy.deserters.remove(&id);
                continue;
            };
            let stored = &self.units[index];
            let (unit, until) = (stored.state, stored.next_hit_tick);
            let looks = (self.tick.0 + u64::from(id.0)).is_multiple_of(hz);
            if self.tick.0 >= until
                || self.embarked(id)
                || (looks && !self.vision.anyone_sees(unit.position.tile_floor()))
            {
                // The removal reads the set: this one is counted out already.
                self.remove_unit(id);
                self.economy.deserters.remove(&id);
                continue;
            }
            // An order given to it since: drop the order.
            if unit.task != UnitTask::Deserting
                || stored.order.is_some()
                || self.economy.garrison_orders.contains_key(&id)
            {
                self.release_from_service(id);
            }
            self.walk_away(id);
            changed.push(id);
        }
    }

    fn walk_away(&mut self, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = self.units[index].state;
        let (num, den) = self.movement_speed(unit.kind, unit.player);
        let pace = i32::try_from(num / den.max(1)).unwrap_or(1).max(1);
        let ahead = FACINGS.iter().position(|&f| f == unit.facing).unwrap_or(0);
        // Round an obstacle: ahead, then either side, then the right angles.
        let side = if id.0.is_multiple_of(2) { 1 } else { 7 };
        let turns = [0, side, 8 - side, 2 * side, 16 - 2 * side];
        let from = unit.position;
        // Something was built over him: any step leads out.
        let shut_in = self.economy.blocked_tiles.contains(&from.tile_floor());
        let next = turns.iter().find_map(|turn| {
            let (dx, dy) = HEADINGS[(ahead + turn) % 8];
            let reach = if dx != 0 && dy != 0 {
                (pace * 181 / 256).max(1)
            } else {
                pace
            };
            let to = WorldPosition::new(from.x + dx * reach, from.y + dy * reach);
            // Every gate is open to him.
            let tile = to.tile_floor();
            (self.config.valid_map_position(to)
                && (shut_in
                    || self.economy.gate_tiles.contains_key(&tile)
                    || (!self.economy.blocked_tiles.contains(&tile)
                        && self
                            .unit_tile_passable(unit.kind, tile, &|| false)
                            .unwrap_or(false))))
            .then_some(to)
        });
        let state = &mut self.units[index].state;
        state.task = UnitTask::Deserting;
        state.previous_position = from;
        state.moving = next.is_some();
        match next {
            Some(to) => state.position = to,
            // Walled in: try another way next tick.
            None => state.facing = FACINGS[(ahead + 2 * side) % 8],
        }
        let chunk = aoe_core::ChunkCoord::from_position(state.position);
        if self.units[index].bucket != chunk {
            self.move_bucket(index, chunk);
        }
    }
}
