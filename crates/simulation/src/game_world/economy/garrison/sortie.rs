//! A town ends its own siege (#2456). Raiders that stand near a shelter, out of
//! its arrows, keep its villagers inside for as long as they like. When the
//! villagers inside outnumber them well, they come out and attack; they go on
//! while the odds hold, and are pulled back like any other once they do not.
use super::office::Seat;
use super::*;
use aoe_core::TileCoord;

/// How far from its shelter a town fights, in tiles.
const SORTIE_TILES: i32 = 20;
/// Villagers inside for each raider before they come out.
const ODDS_TO_START: usize = 4;
/// Villagers still fighting for each raider below which they turn back.
const ODDS_TO_GO_ON: usize = 2;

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
        for unit in self.query(area).0 {
            if unit.hp > 0
                && self.is_enemy(player, unit.player)
                && super::super::general::role(unit.kind).is_some()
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
        for seat in seats {
            // A castle's own arrows reach far, and it holds a works' few builders, not a town.
            let Some(town) = self
                .economy
                .buildings
                .get(&seat.shelter)
                .filter(|b| b.kind == BuildingKind::TownCenter)
            else {
                continue;
            };
            let inside: Vec<_> = town
                .garrison
                .iter()
                .filter(|g| g.intent.office && g.unit.kind == UnitKind::Villager)
                .map(|g| g.unit.id)
                .collect();
            if inside.is_empty() {
                continue;
            }
            let (raiders, standing) = self.besiegers(seat.player, seat.at);
            if raiders.is_empty() || !standing || inside.len() < ODDS_TO_START * raiders.len() {
                continue;
            }
            self.route_metrics.office_sorties += 1;
            self.release_matching(seat.shelter, |g| inside.contains(&g.unit.id), false);
            for (index, &id) in inside.iter().enumerate() {
                // A villager without a free exit is still inside: its order is refused.
                let _ = self.issue_attack_in_combat_phase(
                    seat.player,
                    id,
                    raiders[index % raiders.len()],
                );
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
