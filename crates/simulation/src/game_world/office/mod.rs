//! Territory-bound command slots and their deterministic mailboxes.
use super::GameWorld;
use crate::{StewardSettings, VassalSettings};
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

mod checkpoint;
mod civic;
pub use civic::{CivicCard, CivicGoal, CivicOutcomes};
mod economy;
mod feed;
pub use feed::{BriefingCard, FEED_ALERTS, FeedReport, REPORTS_PER_RANK, ReportNews};
mod income;
mod intelligence;
pub use intelligence::{
    IntelContact, IntelContactKind, IntelDiscovery, IntelDiscoveryKind, IntelReport,
};
#[cfg(test)]
mod tests;
pub(crate) use income::OfficeIncome;
mod province;
mod realm;
mod reports;
mod roster;
pub(crate) mod worker;
pub(crate) use province::Provinces;
mod works;
pub use works::WorksGoal;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum OfficeRank {
    General,
    Lieutenant,
    Centurion,
    Sergeant,
    Steward,
    Prefect,
    Castellan,
    WardenOfTheMarch,
    MasterBuilder,
    Admiral,
    Commodore,
    Captain,
    Viceroy,
    Margrave,
    Pioneer,
    Archbishop,
    Bishop,
    Abbot,
    Spymaster,
    RangerCaptain,
    Outrider,
}

impl OfficeRank {
    fn commands(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::General, Self::Lieutenant)
                | (Self::Lieutenant, Self::Centurion)
                | (Self::Centurion, Self::Sergeant)
                | (Self::Steward, Self::Prefect)
                | (Self::WardenOfTheMarch, Self::Castellan)
                | (Self::Castellan, Self::MasterBuilder)
                | (Self::Admiral, Self::Commodore)
                | (Self::Commodore, Self::Captain)
                | (Self::Viceroy, Self::Margrave)
                | (Self::Margrave, Self::Pioneer)
                | (Self::Archbishop, Self::Bishop)
                | (Self::Bishop, Self::Abbot)
                | (Self::Spymaster, Self::RangerCaptain)
                | (Self::RangerCaptain, Self::Outrider)
        )
    }

    fn accepts(self, goal: Goal) -> bool {
        match self {
            Self::General | Self::Lieutenant | Self::Centurion | Self::Sergeant => {
                matches!(goal, Goal::Army(_))
            }
            Self::Steward | Self::Prefect => matches!(goal, Goal::Economy(_)),
            Self::Castellan => matches!(goal, Goal::Works(_) | Goal::WorksOrder(_)),
            Self::WardenOfTheMarch => matches!(
                goal,
                Goal::Works(_) | Goal::WorksOrder(WorksGoal::Fortify { .. })
            ),
            Self::MasterBuilder => matches!(
                goal,
                Goal::WorksOrder(WorksGoal::Build(_) | WorksGoal::Repair)
            ),
            Self::Admiral | Self::Commodore | Self::Captain => matches!(goal, Goal::Navy(_)),
            Self::Outrider => matches!(goal, Goal::Civic(CivicGoal::Scout | CivicGoal::Watch)),
            Self::Bishop => matches!(
                goal,
                Goal::Civic(
                    CivicGoal::Monastery
                        | CivicGoal::Heal
                        | CivicGoal::Convert
                        | CivicGoal::Relics
                        | CivicGoal::Balance
                ) | Goal::ChaplainLoan { .. }
            ),
            Self::Abbot => matches!(
                goal,
                Goal::Civic(
                    CivicGoal::Monastery | CivicGoal::Heal | CivicGoal::Convert | CivicGoal::Relics
                ) | Goal::ChaplainLoan { .. }
            ),
            _ => matches!(goal, Goal::Civic(goal) if civic::ladder(goal).contains(&self)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct OfficeId {
    pub anchor: EntityId,
    pub rank: OfficeRank,
    district: Option<(PlayerId, economy::District)>,
}

impl OfficeId {
    pub const fn new(anchor: EntityId, rank: OfficeRank) -> Self {
        Self {
            anchor,
            rank,
            district: None,
        }
    }

    const fn steward(player: PlayerId, district: economy::District) -> Self {
        Self {
            anchor: EntityId(0),
            rank: OfficeRank::Steward,
            district: Some((player, district)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Territory {
    pub seat: TileCoord,
    pub province: Option<u64>,
}

impl Territory {
    pub const fn site(seat: TileCoord) -> Self {
        Self {
            seat,
            province: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArmyGoal {
    Hold,
    March {
        destination: WorldPosition,
        attack_move: bool,
    },
    Defend(WorldPosition),
    Recruit {
        enabled: bool,
        mix: [u8; 5],
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Goal {
    Army(ArmyGoal),
    Economy(StewardSettings),
    Works(VassalSettings),
    WorksOrder(WorksGoal),
    Navy(crate::NavyGoal),
    Civic(CivicGoal),
    ChaplainLoan { army: OfficeId },
}

impl Goal {
    /// Recruitment and site orders each have their own mailbox.
    fn channel(self) -> usize {
        usize::from(matches!(
            self,
            Self::Army(ArmyGoal::Recruit { .. }) | Self::WorksOrder(_) | Self::ChaplainLoan { .. }
        ))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Intent {
    pub goal: Goal,
    pub at: TileCoord,
    pub priority: u8,
    pub deadline: Option<u64>,
}

impl Intent {
    pub(crate) const fn ongoing(goal: Goal, at: TileCoord) -> Self {
        Self {
            goal,
            at,
            priority: 0,
            deadline: None,
        }
    }
}

pub use reports::{OfficeAlert, OfficeReport, OfficeThreat};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Office {
    pub id: OfficeId,
    pub player: PlayerId,
    pub territory: Territory,
    pub holder: Option<EntityId>,
    pub parent: Option<OfficeId>,
    pub last_report: Option<OfficeReport>,
    period: u64,
    phase: u64,
    direct: [Option<Intent>; 2],
    delegated: [Option<Intent>; 2],
    standing_request: Option<Intent>,
    wake: Option<u64>,
}

impl Office {
    pub fn intent(&self, tick: u64) -> Option<Intent> {
        self.active_intent(0, tick)
    }

    pub(crate) fn direct_intent(&self, tick: u64) -> Option<Intent> {
        self.direct[0].filter(|intent| intent.deadline.is_none_or(|deadline| tick < deadline))
    }

    pub fn recruitment_intent(&self, tick: u64) -> Option<Intent> {
        self.active_intent(1, tick)
    }

    fn active_intent(&self, channel: usize, tick: u64) -> Option<Intent> {
        [self.direct[channel], self.delegated[channel]]
            .into_iter()
            .flatten()
            .find(|intent| intent.deadline.is_none_or(|deadline| tick < deadline))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Offices {
    records: BTreeMap<OfficeId, Office>,
    feeds: BTreeMap<PlayerId, feed::ReportFeed>,
    holders: BTreeMap<(OfficeRank, EntityId), OfficeId>,
    vacant: roster::Vacancies,
    children: BTreeMap<OfficeId, BTreeSet<OfficeId>>,
    phases: PhaseIndex,
    wakes: BTreeMap<OfficeRank, BTreeMap<u64, BTreeSet<OfficeId>>>,
}

impl Offices {
    pub(crate) fn has_rank(&self, rank: OfficeRank) -> bool {
        self.phases.contains_key(&rank)
    }

    pub(crate) fn get(&self, id: OfficeId) -> Option<&Office> {
        self.records.get(&id)
    }

    pub(crate) fn found(
        &mut self,
        id: OfficeId,
        player: PlayerId,
        territory: Territory,
        holder: Option<EntityId>,
        period: u64,
    ) {
        self.found_on_phase(
            id,
            player,
            territory,
            holder,
            period,
            u64::from(id.anchor.0) % period,
        );
    }

    pub(crate) fn found_on_phase(
        &mut self,
        id: OfficeId,
        player: PlayerId,
        territory: Territory,
        holder: Option<EntityId>,
        period: u64,
        phase: u64,
    ) {
        // Conquest can change the realm of a surviving management unit.
        // Its new chain starts with that realm's orders.
        if self
            .records
            .get(&id)
            .is_some_and(|office| office.player != player)
        {
            self.vacate(id);
            let Some(old) = self.records.remove(&id) else {
                return;
            };
            self.vacant.remove(&old);
            if let Some(parent) = old.parent
                && let Some(siblings) = self.children.get_mut(&parent)
            {
                siblings.remove(&id);
            }
            for child in self.children.remove(&id).into_iter().flatten() {
                if let Some(child) = self.records.get_mut(&child) {
                    child.parent = None;
                    child.delegated = [None; 2];
                }
            }
        }
        if let Entry::Vacant(slot) = self.records.entry(id) {
            let office = slot.insert(Office {
                id,
                player,
                territory,
                holder: None,
                period,
                phase,
                parent: None,
                last_report: None,
                direct: [None; 2],
                delegated: [None; 2],
                standing_request: None,
                wake: None,
            });
            if let Some(holder) = holder {
                self.appoint(id, holder);
            } else {
                self.vacant.insert(office);
            }
        }
    }

    pub(crate) fn relocate(&mut self, id: OfficeId, territory: Territory) {
        if let Some(office) = self.records.get_mut(&id) {
            self.vacant.remove(office);
            office.territory = territory;
            if office.holder.is_none() {
                self.vacant.insert(office);
            }
        }
    }

    /// Only same-realm, directly adjacent ranks can form a command edge.
    pub(crate) fn link(&mut self, from: OfficeId, to: OfficeId) -> bool {
        if !from.rank.commands(to.rank) {
            return false;
        }
        let Some(player) = self.records.get(&from).map(|office| office.player) else {
            return false;
        };
        let Some(child) = self
            .records
            .get_mut(&to)
            .filter(|child| child.player == player)
        else {
            return false;
        };
        if child.parent == Some(from) {
            return true;
        }
        if let Some(previous) = child.parent.replace(from) {
            self.children.entry(previous).or_default().remove(&to);
        }
        child.delegated = [None; 2];
        self.children.entry(from).or_default().insert(to);
        true
    }

    pub(crate) fn direct(&mut self, player: PlayerId, id: OfficeId, intent: Intent) -> bool {
        if let Some(office) = self.records.get_mut(&id)
            && player == office.player
            && id.rank.accepts(intent.goal)
        {
            office.direct[intent.goal.channel()] = Some(intent);
            return true;
        }
        false
    }

    pub(crate) fn clear_intent(&mut self, id: OfficeId) {
        if let Some(office) = self.records.get_mut(&id) {
            office.direct[0] = None;
            office.delegated[0] = None;
        }
    }

    pub(crate) fn send(&mut self, from: OfficeId, to: OfficeId, intent: Intent) -> bool {
        if !self
            .records
            .get(&from)
            .is_some_and(|office| office.holder.is_some())
        {
            return false;
        }
        if let Some(child) = self.records.get_mut(&to)
            && child.parent == Some(from)
            && to.rank.accepts(intent.goal)
        {
            child.delegated[intent.goal.channel()] = Some(intent);
            return true;
        }
        false
    }

    pub(crate) fn due(&mut self, rank: OfficeRank, tick: u64) -> Vec<OfficeId> {
        let mut due = Vec::new();
        if let Some(periods) = self.phases.get(&rank) {
            for (&period, phases) in periods {
                due.extend(phases.get(&(tick % period)).into_iter().flatten().copied());
            }
        }
        if let Some(wakes) = self.wakes.get_mut(&rank) {
            while wakes.first_key_value().is_some_and(|(&at, _)| at <= tick) {
                let Some((at, woken)) = wakes.pop_first() else {
                    break;
                };
                for id in woken {
                    if let Some(office) = self.records.get_mut(&id)
                        && office.wake == Some(at)
                    {
                        office.wake = None;
                        if office.holder.is_some() {
                            due.push(id);
                        }
                    }
                }
            }
        }
        due.sort_unstable();
        due.dedup();
        due
    }

    pub(crate) fn report(&mut self, id: OfficeId, report: OfficeReport) {
        let Some(office) = self.records.get_mut(&id) else {
            return;
        };
        if let Some(feed) = self.feeds.get_mut(&office.player) {
            feed.publish(office, &report);
        }
        let alert = report.alert().is_some();
        let at = report.tick.saturating_add(1);
        let parent = office.parent;
        office.last_report = Some(report);
        if alert
            && let Some(parent) = parent
            && let Some(office) = self.records.get_mut(&parent)
            && office.wake.is_none_or(|prior| at < prior)
        {
            office.wake = Some(at);
            self.wakes
                .entry(parent.rank)
                .or_default()
                .entry(at)
                .or_default()
                .insert(parent);
        }
    }

    pub(crate) fn children(&self, id: OfficeId) -> impl Iterator<Item = OfficeId> + '_ {
        self.children.get(&id).into_iter().flatten().copied()
    }

    pub(crate) fn reports(&self, id: OfficeId) -> impl Iterator<Item = (OfficeId, &OfficeReport)> {
        self.children(id)
            .filter_map(|child| Some((child, self.records.get(&child)?.last_report.as_ref()?)))
    }
}

type PhaseIndex = BTreeMap<OfficeRank, BTreeMap<u64, BTreeMap<u64, BTreeSet<OfficeId>>>>;

fn phase_set<'a>(phases: &'a mut PhaseIndex, office: &Office) -> &'a mut BTreeSet<OfficeId> {
    phases
        .entry(office.id.rank)
        .or_default()
        .entry(office.period)
        .or_default()
        .entry(office.phase)
        .or_default()
}

impl GameWorld {
    pub fn office(&self, id: OfficeId) -> Option<&Office> {
        self.economy.offices.get(id)
    }

    pub fn offices(&self) -> impl Iterator<Item = &Office> {
        self.economy.offices.records.values()
    }
}
