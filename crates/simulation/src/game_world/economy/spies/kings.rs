//! Spies is a repeatable, prepaid Castle service. The purchase fixes the list
//! of realms. Peace can take a name off it, a new enemy cannot join for free.
use crate::{GameWorld, UnitKind};
use aoe_core::{PlayerId, TileCoord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const RECENT: u64 = 10 * 60;
const FOLLOW: u64 = 3 * 60;
const FADE: u64 = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Intelligence {
    pub(crate) kings_found: u64,
    pub(crate) pending: BTreeMap<PlayerId, Vec<PlayerId>>,
    pub(crate) departures: BTreeMap<(PlayerId, PlayerId), u64>,
    reports: BTreeMap<(PlayerId, PlayerId), Report>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Report {
    until: u64,
    at: TileCoord,
}

impl Intelligence {
    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        for tick in self.departures.values_mut() {
            *tick = at(*tick);
        }
        for report in self.reports.values_mut() {
            report.until = at(report.until);
        }
    }

    pub(crate) fn cut(
        &mut self,
        buildings: &[crate::game_world::snapshot::BuildingRecord],
        area: aoe_core::TileRect,
    ) {
        let queued: BTreeSet<_> = buildings
            .iter()
            .filter(|b| {
                b.production_queue
                    .iter()
                    .any(|entry| entry.kind.technology() == Some(crate::Tech::Spies))
            })
            .map(|b| b.player)
            .collect();
        self.pending.retain(|p, _| queued.contains(p));
        self.reports.retain(|_, report| area.contains(report.at));
    }

    pub(crate) fn valid(
        &self,
        players: &BTreeSet<PlayerId>,
        save: &crate::WorldSnapshot,
        width: i32,
        height: i32,
    ) -> bool {
        let queued = save
            .buildings
            .iter()
            .filter(|b| {
                b.production_queue
                    .iter()
                    .any(|entry| entry.kind.technology() == Some(crate::Tech::Spies))
            })
            .filter(|b| {
                save.civilisations
                    .iter()
                    .find(|(p, _)| *p == b.player)
                    .map_or_else(
                        || crate::civilisation::CivilisationRules::public().spies_service(),
                        |(_, rules)| rules.spies_service(),
                    )
            })
            .map(|b| b.player);
        queued.collect::<BTreeSet<_>>() == self.pending.keys().copied().collect()
            && self.pending.iter().all(|(p, targets)| {
                players.contains(p)
                    && !targets.is_empty()
                    && targets.windows(2).all(|pair| pair[0] < pair[1])
                    && targets.iter().all(|t| p != t && players.contains(t))
            })
            && self.departures.iter().all(|(&(p, t), &tick)| {
                p != t && players.contains(&p) && players.contains(&t) && tick <= save.tick
            })
            && self.reports.iter().all(|(&(p, t), report)| {
                p != t
                    && players.contains(&p)
                    && players.contains(&t)
                    && report.until
                        <= save
                            .tick
                            .saturating_add(FOLLOW * u64::from(aoe_core::REFERENCE_HZ))
                    && (0..width).contains(&report.at.x)
                    && (0..height).contains(&report.at.y)
            })
    }

    pub(super) fn hash(&self, h: &mut blake3::Hasher) {
        for ((player, enemy), tick) in &self.departures {
            h.update(b"army spotted");
            h.update(&player.0.to_le_bytes());
            h.update(&enemy.0.to_le_bytes());
            h.update(&tick.to_le_bytes());
        }
        for (player, targets) in &self.pending {
            h.update(b"spies paid");
            h.update(&player.0.to_le_bytes());
            h.update(&(targets.len() as u64).to_le_bytes());
            for target in targets {
                h.update(&target.0.to_le_bytes());
            }
        }
        for ((player, target), report) in &self.reports {
            h.update(b"spies report");
            h.update(&player.0.to_le_bytes());
            h.update(&target.0.to_le_bytes());
            h.update(&report.until.to_le_bytes());
            h.update(&report.at.x.to_le_bytes());
            h.update(&report.at.y.to_le_bytes());
        }
    }
}

/// 200 gold times the square root of the combined workforce, rounded
/// down to a whole coin. Even an army with no villagers has a price.
pub(super) fn price(villagers: u64) -> u32 {
    (villagers.max(1).saturating_mul(200 * 200)).isqrt() as u32
}

impl GameWorld {
    fn king_place(&self, player: PlayerId) -> Option<TileCoord> {
        let (king, capital) = self.king(player)?;
        if let Some(id) = capital {
            let rect = self.economy.buildings.get(&id)?.footprint;
            return Some(TileCoord::new(
                rect.min.x + rect.width() / 2,
                rect.min.y + rect.height() / 2,
            ));
        }
        let id = self.economy.embarked.get(&king).copied().unwrap_or(king);
        self.unit(id)
            .filter(|u| u.hp > 0)
            .map(|u| u.position.tile_floor())
    }

    fn fighting(&self, buyer: PlayerId, enemy: PlayerId) -> bool {
        let pair = (buyer.min(enemy), buyer.max(enemy));
        self.diplomacy
            .last_hostile_ticks
            .get(&pair)
            .is_some_and(|&last| {
                self.tick.0.saturating_sub(last) < RECENT * u64::from(self.config.tick_hz)
            })
            && self.has_met(buyer, enemy)
            && self.is_enemy(buyer, enemy)
            && self.at_war(buyer, enemy)
            && !self.defeated(enemy)
            && !self.defeated(buyer)
    }

    /// The buyer's live price and names. The hostile damage index includes
    /// either direction of direct contact and no mere declarations.
    pub fn spies_offer(&self, buyer: PlayerId) -> (u32, Vec<PlayerId>) {
        let mut targets = Vec::new();
        if self
            .economy
            .players
            .get(&buyer)
            .is_none_or(|p| p.age != crate::Age::Imperial)
            || !self
                .player_buildings_of(buyer, crate::BuildingKind::Castle)
                .any(|b| b.is_complete())
        {
            return (0, targets);
        }
        for &enemy in self.diplomacy.opponents.get(&buyer).into_iter().flatten() {
            if self.fighting(buyer, enemy) && self.king_place(enemy).is_some() {
                targets.push(enemy);
            }
        }
        if targets.is_empty() {
            return (0, targets);
        }
        let counts = self.unit_census();
        let villagers = targets
            .iter()
            .filter_map(|p| counts.get(p))
            .map(|row| u64::from(row[UnitKind::Villager as usize]))
            .sum();
        (price(villagers), targets)
    }

    pub(crate) fn finish_spies(&mut self, buyer: PlayerId) {
        let Some(targets) = self.economy.spies.intel.pending.remove(&buyer) else {
            return;
        };
        let until = self.tick.0 + FOLLOW * u64::from(self.config.tick_hz);
        for enemy in targets {
            if self.is_enemy(buyer, enemy)
                && !self.defeated(enemy)
                && !self.defeated(buyer)
                && let Some(at) = self.king_place(enemy)
            {
                self.economy.spies.intel.kings_found += 1;
                self.economy
                    .spies
                    .intel
                    .reports
                    .insert((buyer, enemy), Report { until, at });
            }
        }
    }

    pub(super) fn follow_kings(&mut self) {
        if self.economy.spies.intel.reports.is_empty() {
            return;
        }
        let mut reports = std::mem::take(&mut self.economy.spies.intel.reports);
        reports.retain(|&(buyer, enemy), report| {
            if !self.is_enemy(buyer, enemy) || self.defeated(buyer) {
                return false;
            }
            if self.tick.0 >= report.until {
                return self.tick.0 - report.until < FADE * u64::from(self.config.tick_hz);
            }
            let Some(at) = self.king_place(enemy) else {
                return false;
            };
            report.at = at;
            true
        });
        self.economy.spies.intel.reports = reports;
    }

    /// King's tile only, with opacity in percent. No unit, terrain or
    /// visibility grant. The frozen last observation fades in game time.
    pub fn spies_marks(&self, buyer: PlayerId) -> Vec<(PlayerId, TileCoord, u8)> {
        let fade = FADE * u64::from(self.config.tick_hz);
        self.economy
            .spies
            .intel
            .reports
            .range((buyer, PlayerId(0))..=(buyer, PlayerId(u16::MAX)))
            .filter_map(|(&(_, enemy), report)| {
                let elapsed = self.tick.0.saturating_sub(report.until);
                (elapsed < fade).then(|| (enemy, report.at, 100 - (100 * elapsed / fade) as u8))
            })
            .collect()
    }
}
