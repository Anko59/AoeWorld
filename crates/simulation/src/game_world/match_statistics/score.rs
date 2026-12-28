use super::{GameWorld, UnitKind};
use crate::{Stockpile, Tech};
use aoe_core::PlayerId;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

fn resources(stock: Stockpile) -> u64 {
    [stock.food, stock.wood, stock.gold, stock.stone]
        .into_iter()
        .map(u64::from)
        .sum()
}

impl GameWorld {
    /// Public score categories: military, economy, technology and society.
    /// Use the incremental unit census and the landed relic index. Publish
    /// bands of five points so a score does not expose a rival's exact bank.
    pub fn player_scores(
        &self,
        players: impl Iterator<Item = PlayerId>,
    ) -> BTreeMap<PlayerId, [u32; 4]> {
        let census = self.unit_census();
        let mut relics = BTreeMap::<_, u64>::new();
        for (monastery, count) in self.relic_monasteries() {
            if let Some(building) = self.building(monastery) {
                *relics.entry(building.player).or_default() += u64::from(count);
            }
        }
        let band = |value: u64| (value / 5 * 5).min(u64::from(u32::MAX)) as u32;
        players
            .map(|player| {
                let Some(bank) = self
                    .player_economy(player)
                    .filter(|_| !self.defeated(player))
                else {
                    return (player, [0; 4]);
                };
                let mut military = 0;
                let mut economy = resources(bank.stockpile);
                if let Some(counts) = census.get(&player) {
                    for kind in UnitKind::CODES {
                        let count = u64::from(counts[kind as usize]);
                        if count == 0 {
                            continue;
                        }
                        let value = self
                            .player_unit_training(player, kind)
                            .map_or(0, |training| {
                                let cost = training.cost;
                                [cost.food, cost.wood, cost.gold, cost.stone]
                                    .into_iter()
                                    .map(u64::from)
                                    .sum()
                            })
                            * count;
                        if self.army_class(player, kind).is_some() {
                            military += value;
                        } else {
                            economy += value;
                        }
                    }
                }
                let kills = self
                    .statistics
                    .as_ref()
                    .and_then(|collector| collector.counters.realms.get(usize::from(player.0)))
                    .map_or(0, |realm| realm.kills);
                let mut researched = bank.researched;
                let mut technology = 0;
                while researched != 0 {
                    let code = researched.trailing_zeros() as u8;
                    researched &= researched - 1;
                    if let Some(tech) = Tech::from_code(code)
                        && let Some(row) =
                            crate::civilisation::Catalogue(self.civilisation_rules(player))
                                .technology(tech)
                    {
                        technology += resources(row.cost) / 5;
                    }
                }
                let society = u64::from(bank.population_cap) * 5
                    + relics.get(&player).copied().unwrap_or(0) * 100;
                (
                    player,
                    [
                        band(military / 5 + kills * 10),
                        band(economy / 5),
                        band(technology),
                        band(society),
                    ],
                )
            })
            .collect()
    }
}
