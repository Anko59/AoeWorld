//! A file written for others (a recording, a benchmark stage, a checkpoint) names each realm's
//! civilisation by its id and the catalogue by its hash. It never holds the rules, which are
//! private game data: whoever loads it brings the catalogue.
use super::WorldSnapshot;
use crate::GameWorld;
use crate::civilisation::CivilisationRules;
use aoe_core::PlayerId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CivilisationRefs {
    /// BLAKE3 of the catalogue file, 64 hex digits.
    pub catalogue: String,
    pub seats: Vec<(PlayerId, u16)>,
}

impl GameWorld {
    /// The catalogue the seats' rules come from. From now on the files written from this world
    /// name the civilisations; without it an ordinary save keeps their rules.
    pub fn set_civilisation_catalogue(&mut self, catalogue: [u8; 32]) {
        self.economy.catalogue = Some(catalogue);
    }

    pub fn civilisation_catalogue(&self) -> Option<[u8; 32]> {
        self.economy.catalogue
    }

    /// The rules of every seat that has a civilisation.
    pub fn seat_civilisations(&self) -> impl Iterator<Item = (PlayerId, &CivilisationRules)> {
        let seats = self.economy.civilisations.iter().enumerate();
        seats.filter_map(|(index, seat)| Some((PlayerId(index as u16), &seat.as_ref()?.rules)))
    }

    /// What a file says of the seats' civilisations: none without a catalogue or a civilisation.
    pub fn civilisation_refs(&self) -> Option<CivilisationRefs> {
        let catalogue = self.economy.catalogue?;
        let seats: Vec<_> = self
            .seat_civilisations()
            .map(|(player, rules)| (player, rules.id()))
            .collect();
        (!seats.is_empty()).then(|| CivilisationRefs {
            catalogue: catalogue.iter().map(|byte| format!("{byte:02x}")).collect(),
            seats,
        })
    }
}

impl WorldSnapshot {
    pub(super) fn civilisation_balances_are_valid(&self, players: &BTreeSet<PlayerId>) -> bool {
        self.harvest_progress_is_valid(players)
            && self
                .combat_reward_remainders
                .iter()
                .all(|(player, remainders)| {
                    players.contains(player)
                        && remainders != &[0; 4]
                        && remainders.iter().all(|&rest| rest < 10_000)
                })
    }

    /// Takes the rules out and returns who had which civilisation.
    pub fn take_civilisations(&mut self) -> Vec<(PlayerId, u16)> {
        std::mem::take(&mut self.civilisations)
            .into_iter()
            .map(|(player, rules)| (player, rules.id()))
            .collect()
    }

    /// Gives the seats their rules again, before the restore.
    pub fn put_civilisations(&mut self, rules: Vec<(PlayerId, CivilisationRules)>) {
        self.civilisations = rules;
    }
}
