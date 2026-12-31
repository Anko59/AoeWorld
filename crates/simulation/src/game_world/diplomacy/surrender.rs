use super::*;
use aoe_core::{ConquestEvent, ConquestKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Conquests {
    pub(crate) ai_seats: BTreeSet<PlayerId>,
    pub(super) crowns: BTreeMap<PlayerId, super::crown::Crown>,
    pub(super) pending: Vec<super::capture::Fall>,
    pub(super) history: Vec<ConquestEvent>,
    pub(super) unclaimed: BTreeSet<PlayerId>,
    pub(super) surrendered: BTreeMap<PlayerId, PlayerId>,
}

impl Conquests {
    pub(crate) fn valid(&self, players: &BTreeSet<PlayerId>) -> bool {
        let pair = |loser, winner| {
            loser != winner && players.contains(&loser) && players.contains(&winner)
        };
        self.unclaimed.is_subset(players)
            && self.crowns.keys().all(|owner| players.contains(owner))
            && self
                .history
                .iter()
                .all(|e| pair(e.loser, e.winner) && e.at.x >= 0 && e.at.y >= 0)
            && self.pending.iter().all(|f| pair(f.loser, f.winner))
            && self
                .surrendered
                .iter()
                .all(|(&loser, &winner)| pair(loser, winner))
            && self.surrendered.keys().all(|&loser| {
                let mut next = loser;
                for _ in 0..self.surrendered.len() {
                    let Some(&winner) = self.surrendered.get(&next) else {
                        return true;
                    };
                    next = winner;
                }
                !self.surrendered.contains_key(&next)
            })
    }

    /// A cut retains only the Kings still in the scene.
    pub(crate) fn cut(&mut self, units: &BTreeSet<EntityId>) {
        self.crowns.retain(|_, c| units.contains(&c.king));
        self.pending.clear();
    }

    pub(super) fn hash(&self, hash: &mut blake3::Hasher) {
        if !self.crowns.is_empty() {
            hash.update(b"crowns\0");
            for (player, crown) in &self.crowns {
                hash.update(&player.0.to_le_bytes());
                hash.update(&crown.king.0.to_le_bytes());
                hash.update(&crown.capital.map_or(u32::MAX, |id| id.0).to_le_bytes());
                hash.update(&crown.since.to_le_bytes());
            }
        }
        if (!self.pending.is_empty() || !self.surrendered.is_empty() || !self.unclaimed.is_empty())
            && let Ok(bytes) =
                postcard::to_allocvec(&(&self.pending, &self.surrendered, &self.unclaimed))
        {
            hash.update(b"diplomacy conquests\0");
            hash.update(&bytes);
        }
    }
}

impl GameWorld {
    pub fn set_diplomacy_ai_seats(&mut self, players: &[PlayerId]) {
        self.diplomacy.conquests.ai_seats = players.iter().copied().collect();
        // A new world's units are laid before its seats are known: an AI
        // realm's Stewards then still carry a person's default.
        let new_world = self.tick.0 == 0;
        for home in self.economy.steward_homes.values_mut() {
            home.realm_office = players.contains(&home.player);
            if new_world && home.realm_office {
                home.settings.training = false;
                home.status.settings.training = false;
            }
        }
    }

    /// Whether a computer plays this seat; a snapshot keeps it.
    pub fn diplomacy_ai_seat(&self, player: PlayerId) -> bool {
        self.diplomacy.conquests.ai_seats.contains(&player)
    }

    pub fn surrendered_to(&self, player: PlayerId) -> Option<PlayerId> {
        self.diplomacy.conquests.surrendered.get(&player).copied()
    }

    pub fn defeated(&self, player: PlayerId) -> bool {
        self.surrendered_to(player).is_some()
            || self.diplomacy.conquests.unclaimed.contains(&player)
    }

    pub(crate) fn has_pending_conquest(&self) -> bool {
        !self.diplomacy.conquests.pending.is_empty()
    }

    /// The first blow to cross a threshold wins it. Commit in combat order
    /// after every attack, so reindexing villagers cannot invalidate a hit.
    pub(crate) fn advance_surrender(&mut self, changed: &mut Vec<EntityId>) {
        let _span = self.part_span("combat_surrender");
        if !self.has_pending_conquest() {
            return;
        }
        let fallen = std::mem::take(&mut self.diplomacy.conquests.pending);
        for mut fall in fallen {
            if self.defeated(fall.loser) {
                continue;
            }
            let Some(winner) = self.conquest_successor(fall.loser, fall.winner) else {
                // In a mutual kill there is no living claimant. A dead
                // King cannot win by inheriting his own killer's realm.
                if !fall.seat {
                    self.invalidate_deals(fall.loser);
                    self.diplomacy.conquests.unclaimed.insert(fall.loser);
                }
                continue;
            };
            fall.winner = winner;
            if fall.seat && !self.capture_seat(fall, changed) {
                continue;
            }
            self.concede(fall.loser, winner, changed);
            self.report_conquest(fall.event(ConquestKind::KingdomTaken, self.statistics_tick()));
        }
    }

    fn conquest_successor(&self, loser: PlayerId, mut winner: PlayerId) -> Option<PlayerId> {
        while let Some(next) = self.surrendered_to(winner) {
            winner = next;
        }
        (winner != loser && !self.defeated(winner)).then_some(winner)
    }

    fn concede(&mut self, loser: PlayerId, winner: PlayerId, changed: &mut Vec<EntityId>) {
        self.invalidate_deals(loser);
        self.transfer_conquered_assets(loser, winner, changed);
        let now = self.statistics_tick();
        let spent = self
            .combat
            .projectiles
            .extract_if(.., |_, shot| shot.player == loser);
        for (_, shot) in spent {
            self.combat.impacts.remove(&(shot.impact, shot.id));
            self.combat
                .records
                .finish_attack((shot.attacker, shot.player), now);
        }
        self.diplomacy.conquests.surrendered.insert(loser, winner);
        self.diplomacy
            .offers
            .retain(|&(to, from)| to != loser && from != loser);
        let allies: Vec<_> = self
            .diplomacy
            .stances
            .iter()
            .filter(|&(&(from, _), &stance)| from == loser && stance == DiplomaticStance::Ally)
            .map(|(&(_, to), _)| to)
            .collect();
        self.diplomacy
            .stances
            .retain(|&(from, to), _| from != loser && to != loser);
        for ally in allies {
            self.refresh_team_bonuses(ally);
        }
        self.update_relic_victory();
    }
}
