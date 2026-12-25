//! The Governor (#1971, docs/hierarchy/spec.md sections 2 to 5): a hero unit sitting in a
//! Castle or Town Center. While it sits there it owns the province of that building; it
//! staffs the province with up to six Stewards and one Vassal, paying for them from the
//! realm's stock, and founds a Town Center where the province has resources and no town.
//! A player's order replaces its intent and is held by the King until released or done.
//! Its death leaves the office vacant: the Stewards go on working under their last orders.
use super::*;
use crate::{
    BuildingKind, EconomyError, GameBuilding, StewardSettings, TileVisibility, UnitKind,
    game_world::office::worker::map_due,
};

#[path = "governor/apply.rs"]
mod apply;
#[path = "governor/orders.rs"]
mod orders;
pub use orders::GovernorOrder;
#[path = "governor/claim.rs"]
mod claim;
#[path = "governor/expansion.rs"]
mod expansion;
#[path = "governor/status.rs"]
mod status;
pub use status::GovernorStatus;
use status::distance;

/// Design capacity of one Governor (spec section 3), not a performance cap.
pub const GOVERNOR_STEWARDS: usize = 6;
pub const GOVERNOR_VASSALS: usize = 1;
/// Towns of one province a Governor's card names (the wire's bound).
pub const GOVERNOR_TOWNS: usize = 8;
const PERIOD_SECONDS: u64 = 5;
/// A Town Center this near the named place counts as the one the order asked for.
const NEAR_TILES: i32 = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GovernorGoal {
    /// The resource mix (food, wood, gold, stone) of the province's Stewards.
    Focus([u8; 4]),
    /// Found a Town Center near the intent's place.
    FoundTown,
    /// Train a Steward at the Town Center at the intent's place.
    TrainSteward,
}

/// Who rules a province (the far view colours it by this).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProvinceRule {
    Ungoverned,
    Governed(PlayerId),
    Contested,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GovernorCard {
    pub holder: Option<EntityId>,
    pub province: u64,
    pub building: Option<EntityId>,
    pub stewards: u8,
    pub vassals: u8,
    pub intent: Option<Intent>,
    pub held_by_king: bool,
    pub report: Option<OfficeReport>,
    /// Steward seats the province's size and resources call for.
    pub capacity: u8,
    /// The province's Town Centers, nearest to the seat first.
    pub towns: [Option<EntityId>; GOVERNOR_TOWNS],
    /// The Castle that holds, or could train, the province's Vassal.
    pub castle: Option<EntityId>,
    /// Resources delivered inside the province in the last minute.
    pub income: [u32; 4],
}

impl OfficeId {
    pub(crate) const fn governor(player: PlayerId, province: u64) -> Self {
        Self {
            anchor: EntityId(0),
            rank: OfficeRank::Governor,
            district: Some((player, economy::District::Province(province))),
        }
    }
}

impl Offices {
    fn governors(&self) -> impl Iterator<Item = &Office> {
        let from = (OfficeRank::Governor, EntityId(0));
        let to = (OfficeRank::Governor, EntityId(u32::MAX));
        self.holders
            .range(from..=to)
            .filter_map(|(_, id)| self.records.get(id))
    }

    pub(crate) fn wake_governor(&mut self, id: OfficeId, at: u64) {
        let Some(office) = self.records.get_mut(&id) else {
            return;
        };
        if office.wake.is_none_or(|prior| at < prior) {
            office.wake = Some(at);
            self.wakes
                .entry(id.rank)
                .or_default()
                .entry(at)
                .or_default()
                .insert(id);
        }
    }

    /// Items the Governors' decisions looked at, cumulative (benchmark row).
    pub(crate) fn governor_work(&self) -> u64 {
        self.governor_work
    }

    fn governor_acted(&mut self, act: GovernorAct) {
        self.governor_acts[act as usize] += 1;
    }
}

#[derive(Clone, Copy)]
enum GovernorAct {
    CentreFunded,
    VassalGarrisoned,
    TrainingEnabled,
    TrainingStopped,
}

enum Action {
    /// The flag marks a player's order that this action fulfils.
    Train(EntityId, UnitKind, bool),
    /// A Town Center, its builder, and whether it carries out the owner's order.
    Build(TileCoord, Option<EntityId>, bool),
    Focus(EntityId, [u8; 4]),
    Finish,
    /// Send the Vassal into the Castle.
    Garrison(EntityId, EntityId),
    /// Switch villager training on or off for this Steward.
    Training(EntityId, bool),
}

struct Plan {
    id: OfficeId,
    actions: Vec<Action>,
    report: OfficeReport,
    work: u64,
    vacate: bool,
}

struct Town {
    id: EntityId,
    complete: bool,
    /// A Steward sits, is queued or is walking in.
    reserved: bool,
    steward: Option<EntityId>,
    queue_free: bool,
    at: TileCoord,
}

#[derive(Default)]
struct Sites {
    towns: Vec<Town>,
    vassals: u8,
    castle: Option<EntityId>,
    /// The Castle whose Vassal is seated or queued.
    vassal_castle: Option<EntityId>,
    work: u64,
}

impl GameWorld {
    /// Town Center foundations Governors paid for and started (benchmark row).
    pub fn governor_centres_funded(&self) -> u64 {
        self.economy.offices.governor_acts[GovernorAct::CentreFunded as usize]
    }

    /// Vassals Governors sent into a Castle of their province (benchmark row).
    pub fn governor_vassals_garrisoned(&self) -> u64 {
        self.economy.offices.governor_acts[GovernorAct::VassalGarrisoned as usize]
    }

    /// Stewards whose villager training a Governor switched on (benchmark row).
    pub fn governor_training_enabled(&self) -> u64 {
        self.economy.offices.governor_acts[GovernorAct::TrainingEnabled as usize]
    }

    /// Stewards whose villager training a Governor switched off (benchmark row).
    pub fn governor_training_stopped(&self) -> u64 {
        self.economy.offices.governor_acts[GovernorAct::TrainingStopped as usize]
    }

    pub fn province_rule(&self, province: u64) -> ProvinceRule {
        let mut owners = self
            .economy
            .offices
            .governors()
            .filter(|office| office.territory.province == Some(province))
            .map(|office| office.player);
        match (owners.next(), owners.next()) {
            (None, _) => ProvinceRule::Ungoverned,
            (Some(first), None) => ProvinceRule::Governed(first),
            (Some(first), Some(second)) if first == second => ProvinceRule::Governed(first),
            _ => ProvinceRule::Contested,
        }
    }

    /// The seated Governor of a realm in a province, if any.
    pub fn province_governor(&self, player: PlayerId, province: u64) -> Option<EntityId> {
        self.office(OfficeId::governor(player, province))?.holder
    }

    pub(in crate::game_world) fn seat_governor(&mut self, unit: EntityId, building: EntityId) {
        let Some((player, seat)) = self.building(building).map(|b| (b.player, b.footprint.min))
        else {
            return;
        };
        let territory = self.office_territory(seat);
        let Some(province) = territory.province else {
            return;
        };
        let id = OfficeId::governor(player, province);
        let period = u64::from(self.config.tick_hz) * PERIOD_SECONDS;
        let offices = &mut self.economy.offices;
        offices.found_on_phase(id, player, territory, Some(unit), period, province % period);
        offices.relocate(id, territory);
        offices.appoint(id, unit);
        self.refresh_governor_status(unit);
    }

    /// The Governor left its building or died: the province is ungoverned
    /// again and the office waits for the next holder.
    pub(in crate::game_world) fn unseat_governor(&mut self, unit: EntityId) {
        if let Some(office) = self.economy.offices.held_by(OfficeRank::Governor, unit) {
            self.governor_lost(office);
        }
    }

    /// A Governor sits in the building that trained it; the Stewards and the Vassal a
    /// Governor trains for its province take their seats the same way.
    pub(in crate::game_world) fn governor_places_trained(
        &mut self,
        player: PlayerId,
        unit: EntityId,
        kind: UnitKind,
        building: EntityId,
    ) {
        let place = match kind {
            UnitKind::Governor => true,
            UnitKind::Steward | UnitKind::Vassal => self.building(building).is_some_and(|b| {
                self.economy
                    .provinces
                    .at(b.footprint.min)
                    .is_some_and(|p| self.province_governor(player, p).is_some())
                    && (kind == UnitKind::Vassal || !self.steward_reserved(&b, Some(unit)))
            }),
            _ => false,
        };
        if place && self.issue_garrison(player, unit, building).is_ok() && kind == UnitKind::Vassal
        {
            self.economy
                .offices
                .governor_acted(GovernorAct::VassalGarrisoned);
        }
    }

    /// The seat's card: staffing against the design capacity, and the intent.
    pub fn governor_card(&self, unit: EntityId) -> Option<GovernorCard> {
        let office = self.office_held_by(OfficeRank::Governor, unit)?;
        let province = office.territory.province?;
        let sites = self.province_sites(office.player, province);
        let now = self.tick.0;
        let mut towns: Vec<_> = sites
            .towns
            .iter()
            .map(|t| (distance(t.at, office.territory.seat), t.id))
            .collect();
        towns.sort_unstable();
        let mut named = [None; GOVERNOR_TOWNS];
        for (slot, (_, id)) in named.iter_mut().zip(towns) {
            *slot = Some(id);
        }
        let district = economy::District::Province(province);
        let income = self
            .economy
            .office_income
            .districts_recent(
                OfficeId::steward(office.player, district),
                now,
                self.config.tick_hz,
            )
            .map(|v| u32::try_from(v).unwrap_or(u32::MAX));
        let capacity = self
            .economy
            .provinces
            .settlement(province)
            .map_or(0, |land| expansion::capacity(land.area, land.resources));
        Some(GovernorCard {
            capacity: capacity as u8,
            towns: named,
            castle: sites.vassal_castle.or(sites.castle),
            income,
            holder: office.holder,
            province,
            building: self.building_at(office.territory.seat),
            stewards: u8::try_from(sites.towns.iter().filter(|t| t.steward.is_some()).count())
                .unwrap_or(u8::MAX),
            vassals: sites.vassals,
            intent: office.intent(now),
            held_by_king: office.direct_intent(now).is_some(),
            report: office.last_report.clone(),
        })
    }

    fn province_sites(&self, player: PlayerId, province: u64) -> Sites {
        let mut sites = Sites::default();
        let inside =
            |b: &GameBuilding| self.economy.provinces.at(b.footprint.min) == Some(province);
        for b in self.player_buildings_of(player, BuildingKind::TownCenter) {
            sites.work += 1;
            if inside(&b) {
                sites.towns.push(Town {
                    id: b.id,
                    complete: b.is_complete(),
                    reserved: self.steward_reserved(&b, None),
                    steward: b
                        .garrison
                        .iter()
                        .find(|g| g.unit.kind == UnitKind::Steward && g.unit.hp > 0)
                        .map(|g| g.unit.id),
                    queue_free: b.production_queue.is_empty(),
                    at: b.footprint.min,
                });
            }
        }
        for b in self.player_buildings_of(player, BuildingKind::Castle) {
            sites.work += 1;
            if !inside(&b) || !b.is_complete() {
                continue;
            }
            let held = b.garrison.iter().any(|g| g.unit.kind == UnitKind::Vassal)
                || b.queued_units().any(|kind| kind == UnitKind::Vassal);
            sites.vassals = sites.vassals.saturating_add(u8::from(held));
            if held && sites.vassal_castle.is_none() {
                sites.vassal_castle = Some(b.id);
            }
            if !held && b.production_queue.is_empty() && sites.castle.is_none() {
                sites.castle = Some(b.id);
            }
        }
        sites
    }

    fn decide_governor(&self, id: OfficeId) -> Option<Plan> {
        let office = self.office(id)?;
        let (holder, player) = (office.holder?, office.player);
        let province = office.territory.province?;
        let now = self.tick.0;
        let mut plan = Plan {
            id,
            actions: Vec::new(),
            report: OfficeReport {
                tick: now,
                ..Default::default()
            },
            work: 1,
            vacate: false,
        };
        let seated = self
            .building_at(office.territory.seat)
            .and_then(|b| self.building(b));
        if !seated.is_some_and(|b| {
            b.garrison
                .iter()
                .any(|g| g.unit.id == holder && g.unit.hp > 0)
        }) {
            plan.vacate = true;
            return Some(plan);
        }
        let intent = office.intent(now);
        let goal = intent.and_then(|intent| match intent.goal {
            Goal::Governor(goal) => Some((goal, intent.at)),
            _ => None,
        });
        let sites = self.province_sites(player, province);
        plan.work += sites.work;
        let seats = sites.towns.iter().filter(|town| town.reserved).count();
        let room = GOVERNOR_STEWARDS.saturating_sub(seats);
        // The King's order for this seat first.
        match goal {
            Some((GovernorGoal::TrainSteward, at)) => {
                let town = sites
                    .towns
                    .iter()
                    .filter(|town| town.complete)
                    .min_by_key(|town| (distance(town.at, at), town.id));
                match town {
                    None => {}
                    Some(town) if town.reserved => plan.actions.push(Action::Finish),
                    Some(town) if town.queue_free && room > 0 => {
                        plan.actions
                            .push(Action::Train(town.id, UnitKind::Steward, true));
                    }
                    Some(_) => {}
                }
            }
            Some((GovernorGoal::FoundTown, at)) => {
                let near = |tile: TileCoord| distance(tile, at) <= NEAR_TILES * NEAR_TILES;
                if self
                    .player_buildings_of(player, BuildingKind::TownCenter)
                    .any(|b| near(b.footprint.min))
                {
                    plan.actions.push(Action::Finish);
                } else if let Some(Action::Build(site, builder, _)) =
                    self.town_site(player, province, [at], None, &mut plan.work)
                {
                    plan.actions.push(Action::Build(site, builder, true));
                }
            }
            Some((GovernorGoal::Focus(weights), _)) => {
                for town in sites.towns.iter().filter(|town| town.steward.is_some()) {
                    let Some(steward) = town.steward else {
                        continue;
                    };
                    // Training is the Governor's own switch, not the owner's mix.
                    let unmixed = self
                        .steward_settings(steward)
                        .map(|settings| StewardSettings {
                            training: false,
                            ..settings
                        });
                    if unmixed == Some(StewardSettings::default()) {
                        plan.actions.push(Action::Focus(steward, weights));
                    }
                }
            }
            None => {}
        }
        // A Steward grows while the province has a place and work for one more
        // villager, and stops while it has not (#2195).
        for town in &sites.towns {
            if let Some(steward) = town.steward
                && let Some(train) = self.steward_training_change(steward)
            {
                plan.actions.push(Action::Training(steward, train));
            }
        }
        plan.report.progress = sites.towns.iter().filter(|t| t.steward.is_some()).count() as u32;
        plan.report.working = seats as u32;
        if matches!(goal, None | Some((GovernorGoal::Focus(_), _))) {
            self.expand_province(office, province, &sites, &mut plan);
        }
        plan.report.stock = self.player_economy(player).map(|p| p.stockpile);
        Some(plan)
    }

    /// The Governors due this tick decide side by side against the frozen world;
    /// their actions are applied here in office order.
    pub(in crate::game_world) fn advance_governors(&mut self) {
        let now = self.tick.0;
        let due = self.economy.offices.due(OfficeRank::Governor, now);
        if due.is_empty() {
            return;
        }
        let plans = map_due(&due, |&id| self.decide_governor(id));
        for plan in plans.into_iter().flatten() {
            self.economy.offices.governor_work += plan.work;
            let id = plan.id;
            if plan.vacate {
                self.governor_lost(id);
                continue;
            }
            let Some((player, province)) =
                self.office(id).map(|o| (o.player, o.territory.province))
            else {
                continue;
            };
            if let Some(province) = province {
                let steward = OfficeId::steward(player, economy::District::Province(province));
                if self.office(steward).is_some() {
                    self.economy.offices.link(id, steward);
                }
            }
            for action in plan.actions {
                self.apply_governor_action(id, player, action);
            }
            self.economy.offices.report(id, plan.report);
            if let Some(holder) = self.office(id).and_then(|office| office.holder) {
                self.refresh_governor_status(holder);
            }
        }
    }
}
