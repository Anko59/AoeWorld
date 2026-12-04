//! Settlement, church and intelligence share the office scheduler and mailboxes.
use super::{worker::map_due, *};
use crate::{BuildingKind, EconomyError, TileVisibility, UnitKind, UnitTask};
use aoe_core::CivicReceiver;

#[path = "civic/actions.rs"]
mod actions;
use actions::Action;

#[path = "civic/chaplains.rs"]
mod chaplains;
#[path = "civic/church.rs"]
mod church;
#[path = "civic/expansion.rs"]
mod expansion;
#[path = "civic/intelligence.rs"]
mod intelligence;
#[path = "civic/orders.rs"]
mod orders;
#[path = "civic/outcomes.rs"]
mod outcomes;
pub use outcomes::CivicOutcomes;
#[path = "civic/survey.rs"]
mod survey;
#[path = "civic/tests.rs"]
#[cfg(test)]
mod tests;

pub use aoe_core::CivicGoal;

const EXPANSION: [OfficeRank; 3] = [
    OfficeRank::Viceroy,
    OfficeRank::Margrave,
    OfficeRank::Pioneer,
];
const CHURCH: [OfficeRank; 3] = [
    OfficeRank::Archbishop,
    OfficeRank::Bishop,
    OfficeRank::Abbot,
];
const INTELLIGENCE: [OfficeRank; 3] = [
    OfficeRank::Spymaster,
    OfficeRank::RangerCaptain,
    OfficeRank::Outrider,
];

pub(super) const fn ladder(goal: CivicGoal) -> [OfficeRank; 3] {
    match goal {
        CivicGoal::Settle | CivicGoal::Annex | CivicGoal::Develop => EXPANSION,
        CivicGoal::Monastery
        | CivicGoal::Heal
        | CivicGoal::Convert
        | CivicGoal::Relics
        | CivicGoal::Balance => CHURCH,
        CivicGoal::Scout | CivicGoal::Watch | CivicGoal::Watchtower => INTELLIGENCE,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CivicCard {
    pub rank: OfficeRank,
    pub holder: Option<EntityId>,
    pub holder_kind: Option<String>,
    pub receiver: CivicReceiver,
    pub territory: Territory,
    pub intent: Option<Intent>,
    pub report: Option<OfficeReport>,
    pub alert: Option<OfficeAlert>,
    pub chaplain_for: Option<EntityId>,
}

impl OfficeId {
    const fn realm(player: PlayerId, rank: OfficeRank) -> Self {
        Self {
            anchor: EntityId(0),
            rank,
            district: Some((player, economy::District::Realm)),
        }
    }

    fn civic_branch(
        headquarters: EntityId,
        player: PlayerId,
        rank: OfficeRank,
        territory: Territory,
    ) -> Self {
        Self {
            anchor: headquarters,
            rank,
            district: if rank == OfficeRank::Abbot {
                Some((player, economy::District::Site(territory.seat)))
            } else {
                territory
                    .province
                    .map(|province| (player, economy::District::Province(province)))
            },
        }
    }
}

impl GameWorld {
    pub fn civic_cards(&self, player: PlayerId, headquarters: EntityId) -> Option<Vec<CivicCard>> {
        let home = self.building(headquarters)?;
        if home.player != player
            || !matches!(home.kind, BuildingKind::TownCenter | BuildingKind::Castle)
        {
            return None;
        }
        let mut cards = Vec::new();
        let mut add = |id: OfficeId| {
            if let Some(office) = self.office(id).filter(|office| office.player == player) {
                cards.push(CivicCard {
                    rank: id.rank,
                    holder: office.holder,
                    receiver: match id.rank {
                        OfficeRank::Viceroy | OfficeRank::Archbishop | OfficeRank::Spymaster => {
                            CivicReceiver::Realm
                        }
                        OfficeRank::Pioneer | OfficeRank::Abbot | OfficeRank::Outrider => {
                            CivicReceiver::Local(office.territory.seat)
                        }
                        _ => CivicReceiver::Region(office.territory.seat),
                    },
                    holder_kind: office.holder.and_then(|holder| {
                        self.unit(holder)
                            .map(|unit| format!("{:?}", unit.kind))
                            .or_else(|| {
                                self.building(holder)
                                    .map(|building| format!("{:?}", building.kind))
                            })
                    }),
                    territory: office.territory,
                    intent: office.intent(self.tick.0),
                    report: office.last_report.clone(),
                    alert: office.last_report.as_ref().and_then(OfficeReport::alert),
                    chaplain_for: office
                        .chaplain_assignment(self.tick.0)
                        .and_then(|army| self.office(army)?.holder),
                });
            }
        };
        for [rank, ..] in [EXPANSION, CHURCH, INTELLIGENCE] {
            let id = OfficeId::realm(player, rank);
            add(id);
            for middle in self
                .economy
                .offices
                .children(id)
                .filter(|child| child.anchor == headquarters)
            {
                add(middle);
                self.economy.offices.children(middle).for_each(&mut add);
            }
        }
        Some(cards)
    }

    pub(in crate::game_world) fn advance_civic_offices(&mut self, changed: &mut Vec<EntityId>) {
        let offices = &mut self.economy.offices;
        if offices
            .phases
            .range(OfficeRank::Viceroy..=OfficeRank::Outrider)
            .next()
            .is_none()
        {
            return;
        }
        let now = self.tick.0;
        let mut due = Vec::new();
        for rank in EXPANSION.into_iter().chain(CHURCH).chain(INTELLIGENCE) {
            due.extend(offices.due(rank, now));
        }
        due.sort_unstable();
        let plans = map_due(&due, |id| self.plan_civic_office(*id, now));
        for (id, actions) in due.into_iter().zip(plans) {
            for action in actions {
                self.apply_civic_action(id, action, changed);
            }
        }
    }

    fn plan_civic_office(&self, id: OfficeId, now: u64) -> Vec<Action> {
        let Some(office) = self.office(id) else {
            return Vec::new();
        };
        let Some(intent) = office.intent(now) else {
            return Vec::new();
        };
        let Some(holder) = office.holder else {
            return Vec::new();
        };
        let Goal::Civic(goal) = intent.goal else {
            return Vec::new();
        };
        let [head, middle, leaf] = ladder(goal);
        let territory = self.office_territory(intent.at);
        let unit = self.unit(holder);
        if !unit.is_some_and(|unit| unit.hp > 0 && unit.player == office.player)
            && !self
                .economy
                .buildings
                .get(&holder)
                .is_some_and(|site| site.hp > 0 && site.player == office.player)
        {
            return vec![Action::Vacate];
        }
        if id.rank == OfficeRank::Outrider
            && let Some(unit) = unit
            && !(now + u64::from(unit.id.0)).is_multiple_of(u64::from(self.config.tick_hz))
            && unit
                .last_hit
                .is_none_or(|hit| now.saturating_sub(hit.tick.0) > 1)
        {
            return Vec::new();
        }
        let mut report = self.economy.offices.aggregate(id, now);
        if let Some(older) = &office.last_report {
            report.threat = report.threat.or(older.threat);
        }
        let mut actions = Vec::new();
        if id.rank == head {
            let branch = OfficeId::civic_branch(holder, office.player, middle, territory);
            if goal == CivicGoal::Balance {
                self.delegate_church_policy(office.player, holder, territory, intent, &mut actions);
            } else {
                actions.push(Action::Delegate(branch, territory, holder, intent));
            }
            if head == OfficeRank::Viceroy {
                let threat = report.threat.filter(|threat| {
                    now.saturating_sub(threat.seen) < u64::from(self.config.tick_hz) * 30
                        && self
                            .economy
                            .provinces
                            .contains(territory.province, threat.at)
                });
                let defences = threat.map(|threat| threat.at).or_else(|| {
                    if goal == CivicGoal::Annex {
                        self.civic_frontier_crossing(office.player, territory)
                    } else {
                        None
                    }
                });
                if let Some(at) = defences
                    && let Some(general) = self.civic_guard(office, at)
                {
                    actions.push(Action::AskArmy(general, at));
                }
            }
        } else if id.rank == OfficeRank::Bishop {
            self.plan_bishop(office, goal, intent, &mut report, &mut actions);
        } else if id.rank == middle {
            let leaf = OfficeId::civic_branch(id.anchor, office.player, leaf, territory);
            let holder = self.civic_holder(office, goal, intent.at);
            report.needs = u32::from(holder.is_none());
            if let Some(holder) = holder
                && leaf.rank.accepts(intent.goal)
            {
                actions.push(Action::Delegate(leaf, territory, holder, intent));
            }
            if middle == OfficeRank::RangerCaptain {
                self.plan_watch(office, goal, intent.at, &mut report, &mut actions);
            }
        } else {
            match leaf {
                OfficeRank::Pioneer => {
                    self.plan_pioneer(office, goal, intent.at, &mut report, &mut actions)
                }
                OfficeRank::Abbot => {
                    self.plan_abbot(office, goal, intent.at, &mut report, &mut actions)
                }
                _ => self.plan_outrider(office, goal, intent.at, &mut report, &mut actions),
            }
        }
        if !matches!(actions.last(), Some(Action::Vacate)) {
            actions.push(Action::Report(report));
        }
        actions
    }

    fn civic_holder(&self, office: &Office, goal: CivicGoal, at: TileCoord) -> Option<EntityId> {
        match ladder(goal)[2] {
            OfficeRank::Pioneer => Some(office.id.anchor),
            _ => {
                let available = |unit: &crate::GameUnit| {
                    intelligence::scout(unit)
                        && !unit.auto_scout
                        && self.general_controller(unit.id).is_none()
                };
                let outrider = OfficeId::civic_branch(
                    office.id.anchor,
                    office.player,
                    OfficeRank::Outrider,
                    office.territory,
                );
                self.office(outrider)
                    .and_then(|leaf| leaf.holder)
                    .filter(|&id| {
                        self.unit(id).is_some_and(|unit| {
                            unit.player == office.player && unit.hp > 0 && available(&unit)
                        })
                    })
                    .or_else(|| self.civic_unit(office, at, available))
                    .or_else(|| {
                        self.building(office.id.anchor).and_then(|home| {
                            self.civic_unit(office, center(home.footprint), available)
                        })
                    })
            }
        }
    }

    fn civic_site(&self, player: PlayerId, kind: BuildingKind, at: TileCoord) -> Option<EntityId> {
        self.player_buildings_of(player, kind)
            .filter(|building| building.hp > 0)
            .map(|building| (distance(center(building.footprint), at), building.id))
            .filter(|&(dist, _)| dist <= 48 * 48)
            .min()
            .map(|(_, id)| id)
    }

    fn civic_unit(
        &self,
        office: &Office,
        at: TileCoord,
        eligible: impl Fn(&crate::GameUnit) -> bool,
    ) -> Option<EntityId> {
        let mut best = None;
        let rect = aoe_core::TileRect::from_xywh(at.x - 48, at.y - 48, 97, 97)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        self.visit_units_in_rect(rect, |unit| {
            if unit.player == office.player && unit.hp > 0 && eligible(unit) {
                let key = (distance(unit.position.tile_floor(), at), unit.id);
                if best.is_none_or(|old| key < old) {
                    best = Some(key);
                }
            }
        });
        best.map(|(_, id)| id)
    }
}

impl Offices {
    fn wake_civic_office(&mut self, id: OfficeId, at: u64) {
        if let Some(office) = self.records.get_mut(&id) {
            office.wake = Some(at);
            self.wakes
                .entry(id.rank)
                .or_default()
                .entry(at)
                .or_default()
                .insert(id);
        }
    }
}

fn civic_period(rank: OfficeRank, hz: u32) -> u64 {
    match rank {
        OfficeRank::Viceroy | OfficeRank::Archbishop => u64::from(hz) * 30,
        OfficeRank::Margrave | OfficeRank::Bishop | OfficeRank::Spymaster => u64::from(hz) * 5,
        OfficeRank::Outrider => 1,
        _ => u64::from(hz),
    }
}

fn center(rect: aoe_core::TileRect) -> TileCoord {
    TileCoord::new(
        rect.min.x + rect.width() / 2,
        rect.min.y + rect.height() / 2,
    )
}

fn distance(a: TileCoord, b: TileCoord) -> u64 {
    u64::from(a.x.abs_diff(b.x)).pow(2) + u64::from(a.y.abs_diff(b.y)).pow(2)
}
