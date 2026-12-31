//! A town ends its own siege (#2456). Raiders that stand near a shelter, out of
//! its arrows, keep its villagers inside for as long as they like. When the
//! villagers inside outnumber them well, they come out and attack; they go on
//! while the odds hold, and are pulled back like any other once they do not.
//! A town that turned back does not try again at once: raiders that come and go
//! would have its villagers run in and out all day.
//! They stay the office's all the while, and keep the work they left.
use super::office::Seat;
use super::*;
use aoe_core::TileCoord;
use std::collections::BTreeMap;

/// How far from its shelter a town fights, in tiles.
const SORTIE_TILES: i32 = 20;
/// Villagers inside for each raider before they come out.
const ODDS_TO_START: usize = 4;
/// Villagers still fighting for each raider below which they turn back.
const ODDS_TO_GO_ON: usize = 2;
/// Seconds from one chance of a town to come out to its next; each town has its own moment,
/// from its id, so that a save needs to keep nothing.
const SECONDS_BETWEEN: u64 = 30;

impl GameWorld {
    /// The armed enemies `player` sees around `at`, and whether all of them stand still.
    fn besiegers(&self, player: PlayerId, at: TileCoord) -> (Vec<EntityId>, bool) {
        let area = TileRect::from_xywh(
            at.x - SORTIE_TILES,
            at.y - SORTIE_TILES,
            2 * SORTIE_TILES + 1,
            2 * SORTIE_TILES + 1,
        );
        let (mut found, mut standing) = (Vec::new(), true);
        for unit in self.query_standing(area).0 {
            if unit.hp > 0
                && !self.is_deserter(unit.id)
                && self.is_enemy(player, unit.player)
                && self.soldier_role(unit.player, unit.kind).is_some()
                && self.unit_visible_to(player, unit.id)
            {
                standing &= !unit.moving;
                found.push(unit.id);
            }
        }
        found.sort_unstable();
        (found, standing)
    }

    /// Sends the pulled-back villagers of each besieged Town Center at the raiders around it.
    pub(super) fn sortie(&mut self, seats: &[Seat]) {
        let second = self.tick.0 / u64::from(self.config.tick_hz);
        for seat in seats {
            if !(second + u64::from(seat.shelter.0)).is_multiple_of(SECONDS_BETWEEN) {
                continue;
            }
            // A castle's own arrows reach far, and it holds a works' few builders, not a town.
            let Some(town) = self
                .economy
                .buildings
                .get(&seat.shelter)
                .filter(|b| b.kind == BuildingKind::TownCenter)
            else {
                continue;
            };
            let inside: BTreeMap<_, _> = town
                .garrison
                .iter()
                .filter(|g| g.intent.called_out() && g.unit.kind == UnitKind::Villager)
                .map(|g| (g.unit.id, g.intent))
                .collect();
            if inside.is_empty() {
                continue;
            }
            let (raiders, standing) = self.besiegers(seat.player, seat.at);
            if raiders.is_empty() || !standing || inside.len() < ODDS_TO_START * raiders.len() {
                continue;
            }
            // One behind a river or a wall cannot be driven off, and shoots at who tries.
            let footprint = town.footprint;
            if !raiders
                .iter()
                .all(|&r| self.can_walk_to(seat.player, footprint, r))
            {
                continue;
            }
            self.route_metrics.office_sorties += 1;
            self.release_matching(seat.shelter, |g| inside.contains_key(&g.unit.id), false);
            for (index, (&id, &intent)) in inside.iter().enumerate() {
                if self.unit(id).is_none() {
                    continue; // no free exit: still inside
                }
                self.economy.safety.sorties.insert(id, intent);
                let _ = self.issue_attack_in_combat_phase(
                    seat.player,
                    id,
                    raiders[index % raiders.len()],
                );
            }
        }
    }

    /// Whether a villager can walk from a door of `town` to where `raider` stands, as far as the
    /// region layer can tell; what it cannot decide counts as yes.
    fn can_walk_to(&self, player: PlayerId, town: TileRect, raider: EntityId) -> bool {
        let radius = UnitKind::Villager.collision_radius();
        let (Some(raider), Some(bucket)) =
            (self.unit(raider), aoe_map::LandBucket::for_radius(radius))
        else {
            return false;
        };
        let to = raider.position.tile_floor();
        perimeter(town)
            .into_iter()
            .filter(|&door| self.tile_passable(door))
            .any(|door| {
                !matches!(
                    self.land_reachable_bounded(player, bucket, door, to),
                    Ok(aoe_map::RegionReachability::Unreachable)
                )
            })
    }

    /// Sends the villagers whose sortie is over back to the work they left. One that stands in
    /// danger is left to be pulled back, one with another order has its own way.
    pub(super) fn end_sorties(&mut self) {
        let out: Vec<_> = self.economy.safety.sorties.keys().copied().collect();
        for id in out {
            let fights = self.combat.attackers.contains_key(&id);
            let unit = self.unit(id).filter(|u| u.hp > 0);
            // Danger is current only for realms read on this tick.
            if unit.is_some_and(|u| fights || !self.safety_turn(u.player)) {
                continue;
            }
            let idle = unit.filter(|u| u.task == UnitTask::Idle);
            if idle.is_some_and(|u| self.office_danger_at(u.player, u.position.tile_floor())) {
                continue;
            }
            let intent = self.economy.safety.sorties.remove(&id);
            if let (Some(unit), Some(intent)) = (idle, intent) {
                self.resume_sheltered_work(unit.player, id, intent);
                if intent.hired && self.economy.builders.contains_key(&id) {
                    self.economy.dispatch.hired.insert(id);
                }
            }
        }
    }

    /// Leaves out of `threatened` the villagers fighting raiders near their shelter at odds that
    /// still hold; the others are pulled back.
    pub(super) fn keep_sorties(
        &self,
        player: PlayerId,
        seats: &[Seat],
        threatened: &mut Vec<EntityId>,
    ) {
        let mut fighting: Vec<(EntityId, EntityId)> = threatened
            .iter()
            .filter_map(|&id| Some((id, self.combat.attackers.get(&id)?.target)))
            .collect();
        for seat in seats.iter().filter(|seat| seat.player == player) {
            if fighting.is_empty() {
                return;
            }
            let (raiders, _) = self.besiegers(player, seat.at);
            let (near, rest): (Vec<_>, Vec<_>) = fighting
                .into_iter()
                .partition(|(_, target)| raiders.binary_search(target).is_ok());
            if near.len() >= ODDS_TO_GO_ON * raiders.len() {
                threatened.retain(|id| near.iter().all(|(fighter, _)| fighter != id));
            }
            fighting = rest;
        }
    }
}
