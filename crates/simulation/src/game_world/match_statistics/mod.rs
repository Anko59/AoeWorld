//! Observational event counters, independent of decisions and replay hashes.
use crate::{GameWorld, UnitKind};
use aoe_core::{DiplomaticStance, EntityId, PlayerId, REFERENCE_HZ};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod army;
mod battles;
mod counters;
mod fights;
mod minute;
mod recent;
mod records;
mod score;
mod tally;
mod waste;
pub use army::class as army_class;
pub(crate) use battles::{BattleImpact, Battles};
pub use battles::{BattleSide, BattleStatistics};
pub use fights::{Fight, FightSide};
pub use minute::{MinuteStatistics, RealmMinute};
pub(crate) use records::{CombatCheckpoint, CombatRecords, Credit};
pub use records::{CombatRecord, SelectedCombatRecord};
pub(crate) use waste::Waste;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Realm {
    villagers: u32,
    changed_at: u64,
    villager_ticks: u64,
    deliveries: [u64; 4],
    villager_deliveries: [u64; 4],
    kills: u64,
    reportable_kills: u64,
    losses: u64,
    cargo_losses: u64,
    voluntary: u64,
}

impl Realm {
    fn integrate(&mut self, tick: u64) {
        self.villager_ticks += u64::from(self.villagers) * tick.saturating_sub(self.changed_at);
        self.changed_at = self.changed_at.max(tick);
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct StatisticsCheckpoint {
    sampled_at: u64,
    realms: Vec<Realm>,
    pairs: Vec<EncounterStatistics>,
}

#[derive(Debug, Default)]
pub(crate) struct Collector {
    counters: StatisticsCheckpoint,
    pair_indexes: aoe_map::FastMap<(PlayerId, PlayerId, u8, bool, bool), usize>,
    seats: BTreeSet<PlayerId>,
    /// Since the last start or load only: what the minute records tell from.
    fights: fights::Fights,
    told: std::collections::BTreeMap<PlayerId, (u64, u64)>,
    told_at: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Death {
    Unattributed,
    UncreditedCombat,
    Voluntary,
    Weapon(EntityId, PlayerId),
    Cargo(Option<(EntityId, PlayerId)>),
}

impl Death {
    pub(crate) fn cargo(self) -> Self {
        match self {
            Self::Voluntary => Self::Voluntary,
            Self::Weapon(id, owner) => Self::Cargo(Some((id, owner))),
            Self::Cargo(source) => Self::Cargo(source),
            _ => Self::Cargo(None),
        }
    }

    pub(crate) fn source(self) -> Option<(EntityId, PlayerId)> {
        match self {
            Self::Weapon(id, player) => Some((id, player)),
            Self::Cargo(source) => source,
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct EncounterStatistics {
    pub attacker: PlayerId,
    pub victim: PlayerId,
    pub stance: DiplomaticStance,
    pub outgoing_visible: bool,
    pub incoming_visible: bool,
    pub kills: u64,
    pub cargo: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct RealmStatistics {
    pub player: PlayerId,
    pub stock: [u32; 4],
    pub population: [u32; 2],
    pub villagers: u32,
    pub composition: [u32; 5],
    pub army_cost: [u64; 4],
    pub tiles: u64,
    pub share_ppm: u32,
    pub kills: u64,
    pub reportable_kills: u64,
    pub losses: u64,
    pub cargo_losses: u64,
    pub voluntary: u64,
    pub deliveries: [u64; 4],
    pub villager_deliveries: [u64; 4],
    pub villager_ticks: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MatchStatistics {
    pub start: u64,
    pub tick: u64,
    pub realms: Vec<RealmStatistics>,
    pub pairs: Vec<EncounterStatistics>,
}

impl EncounterStatistics {
    fn key(&self) -> (PlayerId, PlayerId, u8, bool, bool) {
        (
            self.attacker,
            self.victim,
            self.stance as u8,
            self.outgoing_visible,
            self.incoming_visible,
        )
    }
}

impl Collector {
    fn realm(&mut self, player: PlayerId) -> &mut Realm {
        let index = usize::from(player.0);
        if index >= self.counters.realms.len() {
            self.counters.realms.resize_with(index + 1, Realm::default);
        }
        &mut self.counters.realms[index]
    }

    pub(crate) fn villagers(&mut self, player: PlayerId, tick: u64, added: bool, count: u32) {
        let realm = self.realm(player);
        realm.integrate(tick);
        if added {
            realm.villagers += count;
        } else {
            realm.villagers -= count;
        }
    }

    pub(crate) fn deliver(&mut self, player: PlayerId, villager: bool, kind: usize, amount: u32) {
        let realm = self.realm(player);
        realm.deliveries[kind] += u64::from(amount);
        if villager {
            realm.villager_deliveries[kind] += u64::from(amount);
        }
    }

    fn death(&mut self, victim: PlayerId, cause: Death, credit: Option<EncounterStatistics>) {
        let realm = self.realm(victim);
        if matches!(cause, Death::Voluntary) {
            realm.voluntary += 1;
            return;
        }
        realm.losses += 1;
        let cargo = matches!(cause, Death::Cargo(_));
        realm.cargo_losses += u64::from(cargo);
        let Some(credit) = credit else {
            return;
        };
        let source = self.realm(credit.attacker);
        source.kills += 1;
        source.reportable_kills += u64::from(credit.outgoing_visible);
        let index = *self.pair_indexes.entry(credit.key()).or_insert_with(|| {
            self.counters.pairs.push(credit);
            self.counters.pairs.len() - 1
        });
        let pair = &mut self.counters.pairs[index];
        pair.kills += 1;
        pair.cargo += u64::from(cargo);
    }
}

pub(crate) fn reference_tick(tick: u64, hz: u32) -> u64 {
    tick * u64::from(REFERENCE_HZ) / u64::from(hz)
}

impl GameWorld {
    /// Timestamp on the same reference clock as saves.
    pub fn statistics_tick(&self) -> u64 {
        reference_tick(self.tick.0, self.config.tick_hz)
    }

    pub fn start_match_statistics(&mut self, checkpoint: Option<StatisticsCheckpoint>) {
        let census = self.unit_census();
        let tick = self.statistics_tick();
        let mut collector = Collector::default();
        collector.seats.extend(self.economy.players.keys().copied());
        collector.seats.extend(census.keys().copied());
        if let Some(counters) = checkpoint {
            collector.counters = counters;
            for (i, pair) in collector.counters.pairs.iter().enumerate() {
                collector.pair_indexes.insert(pair.key(), i);
            }
        } else {
            collector.counters.sampled_at = tick;
        }
        // Restoring may lose unplaceable units. Credit the saved interval up
        // to the restore tick, then use the census of the restored world.
        for player in collector.seats.clone() {
            let row = collector.realm(player);
            row.integrate(tick);
            row.villagers = census
                .get(&player)
                .map_or(0, |r| r[UnitKind::Villager as usize]);
        }
        collector.told_at = tick;
        self.statistics = Some(Box::new(collector));
    }

    pub fn match_statistics_checkpoint(&self) -> Option<StatisticsCheckpoint> {
        self.statistics.as_ref().map(|c| c.counters.clone())
    }

    pub(crate) fn record_unit_outcome(
        &mut self,
        target: EntityId,
        victim: PlayerId,
        kind: UnitKind,
        cause: Death,
    ) {
        // Combat can cost the owner a unit even when no opponent earns credit.
        if !matches!(cause, Death::Voluntary | Death::Unattributed) {
            let value = battles::own_value(self, victim, kind);
            self.update_load(victim, |row| row.value_lost += value);
            if let Some((_, attacker)) = cause.source()
                && attacker != victim
                && !self.allied_seats(attacker, victim)
            {
                self.update_load(attacker, |row| row.value_destroyed += value);
            }
            self.record_fallen(target, victim, cause, value);
        }
        let mut killer = None;
        if let Death::Weapon(id, attacker) = cause
            && attacker != victim
            && !self.allied_seats(attacker, victim)
        {
            killer = Some(id);
            self.credit_combat_record(
                (id, attacker),
                Credit::Kill,
                self.unit_visible_to(attacker, target),
            );
        }
        self.tally_unit_death(killer, target, kind);
        if self.statistics.is_none() {
            return;
        }
        let credit = cause
            .source()
            .filter(|(_, source)| *source != victim)
            .and_then(|(id, attacker)| {
                let stance = self.diplomatic_stance(attacker, victim);
                (stance != DiplomaticStance::Ally).then(|| EncounterStatistics {
                    attacker,
                    victim,
                    stance,
                    outgoing_visible: !matches!(cause, Death::Cargo(_))
                        && self.unit_visible_to(attacker, target),
                    incoming_visible: self.unit_visible_to(victim, id)
                        || self.building_entity_visible_to(victim, id),
                    kills: 0,
                    cargo: 0,
                })
            });
        if let Some(collector) = &mut self.statistics {
            collector.death(victim, cause, credit);
        }
    }

    /// A unit that is out of the index (folded in a file, aboard a ship) fell
    /// where its killer stands.
    fn record_fallen(&mut self, target: EntityId, owner: PlayerId, cause: Death, value: u64) {
        let source = cause.source();
        let killer = source
            .map(|(_, player)| player)
            .filter(|&player| player != owner && !self.allied_seats(player, owner));
        let at = [Some(target), source.map(|(id, _)| id)]
            .into_iter()
            .flatten()
            .find_map(|id| Some(self.units[*self.lookup.get(&id)?].state.position));
        let now = self.statistics_tick();
        if let (Some(at), Some(collector)) = (at, &mut self.statistics) {
            let fallen = fights::Fallen {
                at: at.tile_floor(),
                owner,
                killer,
                value,
            };
            collector.fights.fell(now, &fallen);
        }
    }

    /// Close the interval using cached census and holdings gauges.
    pub fn take_match_statistics(&mut self) -> MatchStatistics {
        let tick = self.statistics_tick();
        let census = self.unit_census();
        let collector = self.statistics.as_mut().expect("match statistics enabled");
        collector.seats.extend(self.economy.players.keys().copied());
        collector.seats.extend(census.keys().copied());
        let seats = &self.statistics.as_ref().unwrap().seats;
        let mut gauges = Vec::with_capacity(seats.len());
        for &player in seats {
            let mut row = RealmStatistics {
                player,
                ..Default::default()
            };
            if let Some(economy) = self.economy.players.get(&player) {
                let s = economy.stockpile;
                row.stock = [s.food, s.wood, s.gold, s.stone];
                row.population = [economy.population_used, economy.population_cap];
            }
            if let Some(counts) = census.get(&player) {
                army::value(self, counts, &mut row);
            }
            (row.tiles, row.share_ppm) = self.held_land(player);
            gauges.push(row);
        }
        let collector = self.statistics.as_mut().unwrap();
        for row in &mut gauges {
            let realm = collector.realm(row.player);
            realm.integrate(tick);
            row.villagers = realm.villagers;
            row.kills = realm.kills;
            row.reportable_kills = realm.reportable_kills;
            row.losses = realm.losses;
            row.cargo_losses = realm.cargo_losses;
            row.voluntary = realm.voluntary;
            row.deliveries = std::mem::take(&mut realm.deliveries);
            row.villager_deliveries = std::mem::take(&mut realm.villager_deliveries);
            row.villager_ticks = std::mem::take(&mut realm.villager_ticks);
        }
        collector.pair_indexes.clear();
        let pairs = std::mem::take(&mut collector.counters.pairs);
        MatchStatistics {
            start: std::mem::replace(&mut collector.counters.sampled_at, tick),
            tick,
            realms: gauges,
            pairs,
        }
    }
}

impl Collector {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, vector};
        size_of::<Self>()
            + vector(&self.counters.realms)
            + vector(&self.counters.pairs)
            + hash(&self.pair_indexes)
            + self.fights.storage_bytes()
            + crate::game_world::changes::memory::tree(&self.told)
    }
}
