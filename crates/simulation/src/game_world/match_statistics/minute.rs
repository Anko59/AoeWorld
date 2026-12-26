//! What is kept of every minute of the match for whoever runs the server: each
//! realm's age, score, people, buildings and work, who holds which province,
//! and the fights. It changes no decision and no replay hash.
use super::fights::Fight;
use crate::game_world::parallel::par_map_each;
use crate::{BuildingKind, DiplomaticStance, GameWorld, OfficeRank, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, TileCoord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Building and idling among the kinds of work; the four resources come first.
const BUILD: usize = 4;
const IDLE: usize = 5;
const OTHER: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct RealmMinute {
    pub player: PlayerId,
    pub age: u8,
    pub score: [u32; 4],
    /// Worth of the units lost and destroyed in this minute.
    pub value_lost: u64,
    pub value_destroyed: u64,
    /// Units killed and lost since the match began.
    pub kills: u64,
    pub losses: u64,
    /// Counts by kind, the kinds that occur only.
    pub units: Vec<(u16, u32)>,
    pub buildings: Vec<(u16, u32)>,
    /// Workers on food, wood, gold and stone, building, idle and otherwise busy.
    pub work: [u32; 7],
    pub surrendered_to: Option<PlayerId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct MinuteStatistics {
    pub tick: u64,
    pub realms: Vec<RealmMinute>,
    /// The holder of every held province: a realm with a Governor seated there
    /// alone, else the one with the most buildings.
    pub land: Vec<(u64, PlayerId)>,
    pub fights: Vec<Fight>,
    /// What every pair of realms has agreed or declared: allies, at peace
    /// (both hold back) or at war. Who never spoke to another is not here.
    pub pacts: Vec<(PlayerId, PlayerId, DiplomaticStance)>,
}

impl GameWorld {
    /// Closes the minute; nothing without `start_match_statistics`.
    pub fn take_minute_statistics(&mut self) -> Option<MinuteStatistics> {
        let tick = self.statistics_tick();
        let collector = self.statistics.as_ref()?;
        let census = self.unit_census();
        let mut players: BTreeSet<PlayerId> = self.economy.players.keys().copied().collect();
        // Whoever lost the last man in this minute lost him in this minute's row.
        players.extend(collector.told.keys().copied());
        players.extend(census.keys().copied());
        let scores = self.player_scores(players.iter().copied());
        let mut work = self.work_by_realm();
        let (mut buildings, land) = self.buildings_and_land();
        let pacts = self.pacts();
        let mut realms: Vec<RealmMinute> = players
            .into_iter()
            .map(|player| {
                let mut work = work.remove(&player).unwrap_or_default();
                let mut units = Vec::new();
                if let Some(counts) = census.get(&player) {
                    let busy: u32 = work.iter().sum();
                    work[OTHER] = counts[UnitKind::Villager as usize].saturating_sub(busy);
                    units.extend(
                        UnitKind::CODES
                            .iter()
                            .map(|&kind| (kind as u16, counts[kind as usize]))
                            .filter(|(_, count)| *count > 0),
                    );
                }
                RealmMinute {
                    player,
                    age: self
                        .player_economy(player)
                        .map_or(0, |economy| economy.age as u8),
                    score: scores.get(&player).copied().unwrap_or_default(),
                    units,
                    buildings: buildings
                        .remove(&player)
                        .into_iter()
                        .flatten()
                        .map(|(kind, count)| (kind as u16, count))
                        .collect(),
                    work,
                    surrendered_to: self.surrendered_to(player),
                    ..RealmMinute::default()
                }
            })
            .collect();
        let load: Vec<_> = realms
            .iter()
            .map(|realm| self.owner_load(realm.player))
            .collect();
        let collector = self.statistics.as_mut()?;
        for (realm, load) in realms.iter_mut().zip(load) {
            let now = (load.value_lost, load.value_destroyed);
            let last = collector.told.insert(realm.player, now).unwrap_or_default();
            realm.value_lost = now.0.saturating_sub(last.0);
            realm.value_destroyed = now.1.saturating_sub(last.1);
            let total = collector.realm(realm.player);
            (realm.kills, realm.losses) = (total.kills, total.losses);
        }
        let since = std::mem::replace(&mut collector.told_at, tick);
        Some(MinuteStatistics {
            tick,
            realms,
            land,
            fights: collector.fights.told(since, tick),
            pacts,
        })
    }

    fn pacts(&self) -> Vec<(PlayerId, PlayerId, DiplomaticStance)> {
        use DiplomaticStance::{Ally, Enemy, Neutral};
        let mut pairs = BTreeMap::<(PlayerId, PlayerId), [Option<DiplomaticStance>; 2]>::new();
        for (from, to, stance) in self.diplomacy.records() {
            let pair = pairs.entry((from.min(to), from.max(to))).or_default();
            pair[usize::from(from > to)] = Some(stance);
        }
        pairs
            .into_iter()
            .filter_map(|((a, b), said)| {
                let pact = match said {
                    [Some(Enemy), _] | [_, Some(Enemy)] => Enemy,
                    [Some(Ally), Some(Ally)] => Ally,
                    [Some(_), Some(_)] => Neutral,
                    // One hand held out is no pact.
                    _ => return None,
                };
                Some((a, b, pact))
            })
            .collect()
    }

    /// Gatherers by resource, builders and idle villagers of every realm.
    fn work_by_realm(&self) -> BTreeMap<PlayerId, [u32; 7]> {
        let mut work = BTreeMap::<PlayerId, [u32; 7]>::new();
        let gatherers: Vec<(EntityId, usize)> = self
            .gatherers()
            .map(|(id, kind, _)| (id, kind as usize))
            .collect();
        let owners = par_map_each(&gatherers, |(id, kind)| {
            let unit = &self.units[*self.lookup.get(id)?].state;
            (unit.hp > 0 && unit.kind == UnitKind::Villager).then_some((unit.player, *kind))
        });
        for (player, kind) in owners.into_iter().flatten() {
            work.entry(player).or_default()[kind] += 1;
        }
        for unit in self
            .units()
            .filter(|unit| unit.kind == UnitKind::Villager && unit.hp > 0)
        {
            // A gatherer who waits a moment for a free place still gathers.
            if self.economy.gatherers.contains_key(&unit.id) {
                continue;
            }
            let kind = match unit.task {
                UnitTask::Building => BUILD,
                UnitTask::Idle if !unit.moving && !unit.planning => IDLE,
                _ => continue,
            };
            work.entry(unit.player).or_default()[kind] += 1;
        }
        work
    }

    /// Finished buildings of every realm by kind, and who holds each province.
    #[allow(clippy::type_complexity)]
    fn buildings_and_land(
        &self,
    ) -> (
        BTreeMap<PlayerId, BTreeMap<BuildingKind, u32>>,
        Vec<(u64, PlayerId)>,
    ) {
        let standing: Vec<(PlayerId, BuildingKind, TileCoord)> = self
            .economy
            .buildings
            .values()
            .filter(|b| b.hp > 0 && b.is_complete())
            .map(|b| {
                let (min, max) = (b.footprint.min, b.footprint.max);
                let middle = TileCoord::new((min.x + max.x) / 2, (min.y + max.y) / 2);
                (b.player, b.kind, middle)
            })
            .collect();
        let provinces = par_map_each(&standing, |(.., at)| self.economy.provinces.at(*at));
        let mut kinds = BTreeMap::<PlayerId, BTreeMap<BuildingKind, u32>>::new();
        let mut held = aoe_map::FastMap::<(u64, PlayerId), u32>::default();
        for ((player, kind, _), province) in standing.into_iter().zip(provinces) {
            *kinds.entry(player).or_default().entry(kind).or_default() += 1;
            if let Some(province) = province {
                *held.entry((province, player)).or_default() += 1;
            }
        }
        // The most buildings, and of equals the lowest seat, as the far view has it.
        let mut most = BTreeMap::<u64, (u32, std::cmp::Reverse<PlayerId>)>::new();
        for ((province, player), count) in held {
            let claim = (count, std::cmp::Reverse(player));
            let best = most.entry(province).or_insert(claim);
            *best = claim.max(*best);
        }
        let mut holders: BTreeMap<u64, PlayerId> = most
            .into_iter()
            .map(|(province, (_, player))| (province, player.0))
            .collect();
        for (province, player) in self.lone_governors() {
            holders.insert(province, player);
        }
        (kinds, holders.into_iter().collect())
    }

    /// The provinces where the Governors of one realm only are seated.
    fn lone_governors(&self) -> impl Iterator<Item = (u64, PlayerId)> {
        let mut seated = BTreeMap::<u64, Option<PlayerId>>::new();
        for office in self.offices() {
            if let (OfficeRank::Governor, Some(_), Some(province)) =
                (office.id.rank, office.holder, office.territory.province)
            {
                seated
                    .entry(province)
                    .and_modify(|lone| *lone = lone.filter(|player| *player == office.player))
                    .or_insert(Some(office.player));
            }
        }
        seated
            .into_iter()
            .filter_map(|(province, player)| Some((province, player?)))
    }
}
