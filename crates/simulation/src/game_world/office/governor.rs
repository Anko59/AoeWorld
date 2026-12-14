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

#[path = "governor/orders.rs"]
mod orders;
pub use orders::GovernorOrder;
#[path = "governor/status.rs"]
mod status;
pub use status::GovernorStatus;
use status::distance;

/// Design capacity of one Governor (spec section 3), not a performance cap.
pub const GOVERNOR_STEWARDS: usize = 6;
pub const GOVERNOR_VASSALS: usize = 1;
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
}

enum Action {
    /// The flag marks a player's order that this action fulfils.
    Train(EntityId, UnitKind, bool),
    Build(BuildingKind, TileCoord),
    Focus(EntityId, [u8; 4]),
    Finish,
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
    work: u64,
}

impl GameWorld {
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
            self.notify_holder_lost(office);
        }
    }

    /// Why a Governor may not be trained at `building`.
    pub(in crate::game_world) fn governor_trainable(
        &self,
        player: PlayerId,
        building: &GameBuilding,
    ) -> Result<(), EconomyError> {
        let province = self
            .economy
            .provinces
            .at(building.footprint.min)
            .ok_or(EconomyError::WrongUnitKind)?;
        if self.province_governor(player, province).is_some()
            || building
                .queued_units()
                .any(|kind| kind == UnitKind::Governor)
        {
            return Err(EconomyError::GovernorExists);
        }
        Ok(())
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
        if place {
            let _ = self.issue_garrison(player, unit, building);
        }
    }

    /// The seat's card: staffing against the design capacity, and the intent.
    pub fn governor_card(&self, unit: EntityId) -> Option<GovernorCard> {
        let office = self.office_held_by(OfficeRank::Governor, unit)?;
        let province = office.territory.province?;
        let sites = self.province_sites(office.player, province);
        let now = self.tick.0;
        Some(GovernorCard {
            holder: office.holder,
            province,
            building: self.building_at(office.territory.seat),
            stewards: sites.towns.iter().filter(|t| t.steward.is_some()).count() as u8,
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
            sites.vassals += u8::from(held);
            if !held && b.production_queue.is_empty() && sites.castle.is_none() {
                sites.castle = Some(b.id);
            }
        }
        sites
    }

    /// A free 4 x 4 site for a Town Center around `near`, inside the province
    /// and on ground the realm has explored.
    fn town_site(&self, player: PlayerId, province: u64, near: TileCoord) -> Option<TileCoord> {
        let [side, depth] = self.building_footprint(player, BuildingKind::TownCenter);
        let rings = [0, 4, 8, 12, 16, 24];
        let offsets = [
            (0, 0),
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ];
        rings
            .into_iter()
            .flat_map(|d| {
                offsets
                    .into_iter()
                    .filter(move |&o| d > 0 || o == (0, 0))
                    .map(move |o| (d, o))
            })
            .map(|(d, (x, y))| TileCoord::new(near.x + x * d, near.y + y * d))
            .find(|&site| {
                let area = aoe_core::TileRect::from_xywh(site.x, site.y, side, depth);
                area.valid(self.config.width_tiles, self.config.height_tiles)
                    && [area.min, TileCoord::new(area.max.x - 1, area.max.y - 1)]
                        .into_iter()
                        .all(|tile| self.economy.provinces.at(tile) == Some(province))
                    && self.visibility(player, site) != TileVisibility::Unexplored
                    && self
                        .validate_building_placement(player, BuildingKind::TownCenter, site)
                        .is_ok()
            })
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
        plan.work += sites.towns.len() as u64 + 2;
        let seats = sites.towns.iter().filter(|town| town.reserved).count();
        let mut room = GOVERNOR_STEWARDS.saturating_sub(seats);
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
                        room -= 1;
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
                } else if let Some(site) = self.town_site(player, province, at) {
                    plan.actions
                        .push(Action::Build(BuildingKind::TownCenter, site));
                }
            }
            Some((GovernorGoal::Focus(weights), _)) => {
                for town in sites.towns.iter().filter(|town| town.steward.is_some()) {
                    let Some(steward) = town.steward else {
                        continue;
                    };
                    if self.steward_settings(steward) == Some(StewardSettings::default()) {
                        plan.actions.push(Action::Focus(steward, weights));
                    }
                }
            }
            None => {}
        }
        // The standing duties of the office: Stewards in the towns, a Vassal in a Castle.
        for town in sites
            .towns
            .iter()
            .filter(|t| t.complete && !t.reserved && t.queue_free)
        {
            if room == 0 {
                break;
            }
            if !plan
                .actions
                .iter()
                .any(|a| matches!(a, Action::Train(b, ..) if *b == town.id))
            {
                plan.actions
                    .push(Action::Train(town.id, UnitKind::Steward, false));
                room -= 1;
            }
        }
        if usize::from(sites.vassals) < GOVERNOR_VASSALS
            && let Some(castle) = sites.castle
        {
            plan.actions
                .push(Action::Train(castle, UnitKind::Vassal, false));
        }
        // A province with resources and no town of this realm gets one.
        let resources: u64 = self.economy.provinces.resources(province).iter().sum();
        if sites.towns.is_empty()
            && resources > 0
            && !matches!(goal, Some((GovernorGoal::FoundTown, _)))
            && let Some(site) = self.town_site(
                player,
                province,
                self.economy
                    .provinces
                    .seat(province)
                    .unwrap_or(office.territory.seat),
            )
        {
            plan.actions
                .push(Action::Build(BuildingKind::TownCenter, site));
        }
        plan.report.progress = sites.towns.iter().filter(|t| t.steward.is_some()).count() as u32;
        plan.report.working = seats as u32;
        plan.report.needs = sites
            .towns
            .iter()
            .filter(|town| town.complete && !town.reserved)
            .count() as u32;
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
                self.notify_holder_lost(id);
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
                match action {
                    Action::Train(site, kind, order) => {
                        if self.issue_train(player, site, kind).is_ok() && order {
                            self.economy.offices.clear_intent(id);
                        }
                    }
                    Action::Build(kind, at) => {
                        let _ = self.issue_build(player, &[], kind, at, false);
                    }
                    Action::Focus(steward, weights) => {
                        self.set_steward_weights(player, steward, weights);
                    }
                    Action::Finish => self.economy.offices.clear_intent(id),
                }
            }
            self.economy.offices.report(id, plan.report);
            if let Some(holder) = self.office(id).and_then(|office| office.holder) {
                self.refresh_governor_status(holder);
            }
        }
    }
}
