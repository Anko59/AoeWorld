//! A presentation-only journal of the reports offices already publish.
use super::*;
use serde::ser::SerializeStruct;
use std::collections::VecDeque;

pub const REPORTS_PER_RANK: usize = 24;
pub const FEED_ALERTS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ReportNews {
    Status,
    EnemySighted,
    ArmySmaller(u32),
    ArmyArrived,
    FoundationPlaced(crate::BuildingKind),
    ProvinceOfficeStaffed,
    ProvinceOfficeVacant,
    Attack,
    SettlementAttacked,
}

/// Keep the key exact in JavaScript, including 64-bit province identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FeedOffice(pub(super) OfficeId);

impl Serialize for FeedOffice {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use economy::District;
        let mut state = serializer.serialize_struct("FeedOffice", 2)?;
        let OfficeId {
            anchor,
            rank,
            district,
        } = self.0;
        let suffix = match district.map(|(_, district)| district) {
            None => String::new(),
            Some(District::Realm) => "realm".to_owned(),
            Some(District::Province(id)) => format!("province/{id}"),
            Some(District::Site(at)) => format!("{}/{}", at.x, at.y),
            Some(District::Flotilla(id)) => format!("flotilla/{id}"),
        };
        state.serialize_field("rank", &rank)?;
        state.serialize_field("key", &format!("{}/{suffix}", anchor.0))?;
        state.end()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct FeedReport {
    pub sequence: u64,
    pub office: Option<FeedOffice>,
    pub tick: u64,
    pub at: TileCoord,
    pub news: ReportNews,
    pub alert: Option<OfficeAlert>,
    pub strength: u32,
    pub working: u32,
    pub progress: u32,
}

impl FeedReport {
    fn status(office: &Office, report: &OfficeReport) -> Self {
        Self {
            sequence: 0,
            office: Some(FeedOffice(office.id)),
            tick: report.tick,
            at: report.threat.map_or_else(
                || {
                    office
                        .intent(report.tick)
                        .map_or(office.territory.seat, |intent| intent.at)
                },
                |threat| threat.at,
            ),
            news: ReportNews::Status,
            alert: report.alert(),
            strength: report.strength,
            working: report.working,
            progress: report.progress,
        }
    }

    fn changed(office: &Office, report: &OfficeReport) -> Option<Self> {
        let mut entry = Self::status(office, report);
        let province_steward =
            office.id.rank == OfficeRank::Steward && office.territory.province.is_some();
        let prior = office.last_report.as_ref();
        if province_steward && entry.alert == Some(OfficeAlert::HolderLost) {
            if prior.is_some_and(|prior| prior.alert() == entry.alert) {
                return None;
            }
            entry.news = ReportNews::ProvinceOfficeVacant;
            entry.at = office.territory.seat;
            return Some(entry);
        }
        if province_steward
            && office.holder.is_some()
            && entry.alert.is_none()
            && prior.is_none_or(|prior| prior.alert() == Some(OfficeAlert::HolderLost))
        {
            entry.news = ReportNews::ProvinceOfficeStaffed;
            entry.at = office.territory.seat;
            return Some(entry);
        }
        let Some(prior) = prior else {
            if report.threat.is_some() && entry.alert.is_none() {
                entry.news = ReportNews::EnemySighted;
            }
            return Some(entry);
        };
        let sighted =
            report.threat.map(|t| t.at) != prior.threat.map(|t| t.at) && report.threat.is_some();
        let new_alert = entry.alert != prior.alert() && entry.alert.is_some();
        if new_alert || (entry.alert == Some(OfficeAlert::Attacked) && sighted) {
            return Some(entry);
        }
        // A persistent alert needs one entry. Routine updates can resume once it clears.
        if entry.alert.is_some() {
            return None;
        }
        let army = matches!(
            office.id.rank,
            OfficeRank::General
                | OfficeRank::Lieutenant
                | OfficeRank::Centurion
                | OfficeRank::Sergeant
        );
        if sighted {
            entry.news = ReportNews::EnemySighted;
        } else if army && report.strength < prior.strength {
            entry.news = ReportNews::ArmySmaller(prior.strength - report.strength);
        } else if (report.strength, report.working, report.progress)
            == (prior.strength, prior.working, prior.progress)
        {
            return None;
        }
        Some(entry)
    }
}

#[derive(Debug, Default)]
pub(super) struct ReportFeed {
    ranks: BTreeMap<OfficeRank, VecDeque<FeedReport>>,
    alerts: VecDeque<FeedReport>,
    sequence: u64,
}

impl ReportFeed {
    pub(super) fn publish(&mut self, office: &Office, report: &OfficeReport) {
        if let Some(entry) = FeedReport::changed(office, report) {
            self.push(entry);
        }
    }

    fn push(&mut self, mut entry: FeedReport) {
        self.sequence += 1;
        entry.sequence = self.sequence;
        let (entries, limit) = match (entry.alert, entry.office) {
            (None, Some(id)) => (self.ranks.entry(id.0.rank).or_default(), REPORTS_PER_RANK),
            _ => (&mut self.alerts, FEED_ALERTS),
        };
        if entries.len() == limit {
            entries.pop_front();
        }
        entries.push_back(entry);
    }
}

impl Offices {
    pub(super) fn set_feed_players(&mut self, players: &[PlayerId]) {
        let mut previous = std::mem::take(&mut self.feeds);
        for &player in players {
            self.feeds
                .insert(player, previous.remove(&player).unwrap_or_default());
        }
        if self.feeds.is_empty() {
            return;
        }
        // Restored reports already exist at setup. Seed new feeds in date order.
        let mut restored: Vec<_> = self
            .records
            .values()
            .filter_map(|office| {
                let feed = self.feeds.get(&office.player)?;
                (feed.sequence == 0).then_some((office, office.last_report.as_ref()?))
            })
            .collect();
        restored.sort_unstable_by_key(|(office, report)| (report.tick, office.id));
        for (office, report) in restored {
            if let Some(feed) = self.feeds.get_mut(&office.player) {
                feed.push(FeedReport::status(office, report));
            }
        }
    }

    pub(super) fn feed(&self, player: PlayerId, after: u64) -> Vec<FeedReport> {
        let Some(feed) = self.feeds.get(&player).filter(|feed| feed.sequence > after) else {
            return Vec::new();
        };
        let mut entries: Vec<_> = feed
            .ranks
            .values()
            .chain([&feed.alerts])
            .flat_map(|entries| {
                entries
                    .iter()
                    .rev()
                    .take_while(|entry| entry.sequence > after)
            })
            .copied()
            .collect();
        entries.sort_unstable_by_key(|entry| entry.sequence);
        entries
    }

    pub(super) fn latest(&self, player: PlayerId, id: OfficeId) -> Option<FeedReport> {
        let office = self.get(id).filter(|office| office.player == player)?;
        let report = office.last_report.as_ref()?;
        Some(FeedReport::status(office, report))
    }

    pub(crate) fn feed_attack(&mut self, player: PlayerId, tick: u64, at: TileCoord, site: bool) {
        if let Some(feed) = self.feeds.get_mut(&player) {
            let news = if site {
                ReportNews::SettlementAttacked
            } else {
                ReportNews::Attack
            };
            feed.push(FeedReport {
                sequence: 0,
                office: None,
                tick,
                at,
                news,
                alert: Some(OfficeAlert::Attacked),
                strength: 0,
                working: 0,
                progress: 0,
            });
        }
    }

    pub(crate) fn feed_outcome(
        &mut self,
        id: OfficeId,
        tick: u64,
        at: TileCoord,
        news: ReportNews,
    ) {
        let Some(office) = self.records.get(&id) else {
            return;
        };
        let Some(feed) = self.feeds.get_mut(&office.player) else {
            return;
        };
        feed.push(FeedReport {
            sequence: 0,
            office: Some(FeedOffice(id)),
            tick,
            at,
            news,
            alert: None,
            strength: 0,
            working: 0,
            progress: 0,
        });
    }
}

#[derive(Serialize)]
pub struct BriefingCard {
    pub id: FeedOffice,
    pub territory: Territory,
    pub holder: Option<EntityId>,
    pub latest: Option<FeedReport>,
}

impl GameWorld {
    pub(crate) fn set_office_feed_players(&mut self, players: &[PlayerId]) {
        self.economy.offices.set_feed_players(players);
    }

    pub fn office_feed(&self, player: PlayerId, after: u64) -> Vec<FeedReport> {
        self.economy.offices.feed(player, after)
    }

    pub fn office_briefing(&self, player: PlayerId, actor: EntityId) -> Vec<BriefingCard> {
        let mut seats = BTreeSet::new();
        for rank in [
            OfficeRank::General,
            OfficeRank::Lieutenant,
            OfficeRank::Centurion,
            OfficeRank::Sergeant,
            OfficeRank::Steward,
            OfficeRank::Prefect,
            OfficeRank::Castellan,
            OfficeRank::WardenOfTheMarch,
            OfficeRank::MasterBuilder,
            OfficeRank::Admiral,
            OfficeRank::Commodore,
            OfficeRank::Captain,
        ] {
            for id in [
                Some(OfficeId::new(actor, rank)),
                self.economy.offices.held_by(rank, actor),
            ]
            .into_iter()
            .flatten()
            {
                if let Some(office) = self.office(id).filter(|office| office.player == player) {
                    seats.insert(id);
                    seats.extend(office.parent);
                }
            }
        }
        seats
            .into_iter()
            .filter_map(|id| {
                let office = self.office(id).filter(|office| office.player == player)?;
                Some(BriefingCard {
                    id: FeedOffice(id),
                    territory: office.territory,
                    holder: office.holder,
                    latest: self.economy.offices.latest(player, id),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
