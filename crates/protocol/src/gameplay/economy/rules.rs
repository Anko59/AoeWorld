//! Per-entity wire invariants. Each function names the first rule an entity
//! breaks, so a failing state is diagnosable and one bad entity can be repaired
//! or omitted without dropping the whole message.
use super::*;
use crate::gameplay::{RallyTarget, UnitState, automation, garrison};

fn valid_prices(prices: MarketPrices) -> bool {
    [prices.wood, prices.food, prices.stone]
        .iter()
        .all(|price| (MARKET_MIN_PRICE..=MARKET_MAX_PRICE).contains(price))
}
/// Discounts are whole steps of six percent, at most ten neighbours, once per tech.
fn valid_discounts(discounts: &[ResearchDiscount]) -> bool {
    let mut seen = 0_u128;
    discounts.iter().all(|discount| {
        let fresh = seen & discount.tech.bit() == 0;
        seen |= discount.tech.bit();
        fresh && (6..=60).contains(&discount.percent) && discount.percent % 6 == 0
    })
}
fn valid_research(player: &GameplayPlayerState) -> bool {
    let known = Tech::ALL.iter().fold(0, |bits, tech| bits | tech.bit());
    let imported_mask = (Tech::Imported021.bit() << 1) - 1;
    player.researched & !(known | imported_mask) == 0
        && (player.age >= Age::Feudal || player.researched & known & !Tech::Loom.bit() == 0)
        && (player.age >= Age::Feudal) == (player.researched & Tech::FeudalAge.bit() != 0)
        && (player.age >= Age::Castle) == (player.researched & Tech::CastleAge.bit() != 0)
        && (player.age == Age::Imperial) == (player.researched & Tech::ImperialAge.bit() != 0)
        && Tech::ALL
            .iter()
            .all(|tech| player.researched & tech.bit() == 0 || player.age >= tech.min_age())
}

fn upkeep_bound(player: &GameplayPlayerState) -> u32 {
    UnitKind::CODES
        .iter()
        .zip(&player.unit_counts)
        .fold(0_u32, |bill, (kind, &count)| {
            bill.saturating_add(count.saturating_mul(kind.food_upkeep_weight()))
        })
}

/// The first rule `player` breaks.
pub(crate) fn player_rule(player: &GameplayPlayerState) -> Option<&'static str> {
    if player.reserve.share.is_some_and(|s| s > 100) {
        return Some("player.reserve_share");
    }
    if player.food_upkeep_per_minute > 0 && player.food_upkeep_per_minute > upkeep_bound(player) {
        return Some("player.food_upkeep_per_minute");
    }
    if player.held_share_ppm > 1_000_000 {
        return Some("player.holdings_in_range");
    }
    if !valid_research(player) {
        return Some("player.researched_matches_age");
    }
    let report = &player.spies;
    if report.targets.len() > MAX_ECONOMY_PLAYERS
        || report.kings.len() > MAX_ECONOMY_PLAYERS
        || (report.gold == 0) != report.targets.is_empty()
        || report.targets.contains(&player.player)
        || !report.targets.windows(2).all(|pair| pair[0] < pair[1])
        || !report.kings.windows(2).all(|pair| pair[0].0 < pair[1].0)
        || report.kings.iter().any(|&(p, tile, opacity)| {
            p == player.player || tile.checked().is_err() || !(1..=100).contains(&opacity)
        })
    {
        return Some("player.spies");
    }
    if !valid_discounts(&player.research_discounts) {
        return Some("player.research_discounts");
    }
    if !crate::gameplay::heroes::heroes_valid(&player.field_heroes) {
        return Some("player.field_heroes");
    }
    if !valid_prices(player.market_prices) {
        return Some("player.market_prices_in_range");
    }
    None
}

fn rally_rule(building: &GameplayBuildingState) -> Option<&'static str> {
    let r = building.rally_point?;
    let rejects = matches!(
        building.kind,
        BuildingKind::House
            | BuildingKind::Farm
            | BuildingKind::FishTrap
            | BuildingKind::Mill
            | BuildingKind::LumberCamp
            | BuildingKind::MiningCamp
            | BuildingKind::Road
            | BuildingKind::Bridge
            | BuildingKind::PalisadeWall
            | BuildingKind::PalisadeGate
            | BuildingKind::StoneWall
            | BuildingKind::StoneGate
            | BuildingKind::Outpost
            | BuildingKind::Blacksmith
            | BuildingKind::Market
            | BuildingKind::WatchTower
            | BuildingKind::GuardTower
            | BuildingKind::Keep
            | BuildingKind::University
            | BuildingKind::Wonder
    );
    let ground_differs = matches!(r.target, RallyTarget::Ground(p) if p != r.position);
    (r.position.x < 0 || r.position.y < 0 || rejects || ground_differs)
        .then_some("building.rally_point")
}

/// Whether `building` may train `unit`.
fn trains(building: BuildingKind, unit: UnitKind) -> bool {
    building.may_train(unit)
}

/// The first rule `building` breaks.
pub(crate) fn building_rule(building: &GameplayBuildingState) -> Option<&'static str> {
    let complete = building.construction == ConstructionState::Complete;
    if !automation::valid_reseeds(building) {
        return Some("building.farm_reseeds");
    }
    if !garrison::valid(building) {
        return Some("building.garrison");
    }
    if let Some(rule) = rally_rule(building) {
        return Some(rule);
    }
    if building.footprint.min.x < 0 || building.footprint.min.y < 0 {
        return Some("building.footprint_non_negative");
    }
    if building.hp == 0 {
        return Some("building.hp_positive");
    }
    if building.flags.gate_open()
        && !(matches!(
            building.kind,
            BuildingKind::PalisadeGate | BuildingKind::StoneGate
        ) && complete)
    {
        return Some("building.gate_open");
    }
    if building.flags.occupied() && (!complete || building.kind.garrison_capacity() == 0) {
        return Some("building.occupied");
    }
    let footprint_ok = if building.kind == BuildingKind::Bridge {
        building
            .bridge_span
            .is_some_and(|span| span.valid() && span.footprint() == building.footprint)
    } else {
        // A gate in a wall line of constant x (a vertical gate, laid by the
        // Vassal's walls) is the same 4x1 footprint transposed.
        let (w, h) = (building.footprint.width(), building.footprint.height());
        building.bridge_span.is_none()
            && if let Some(side) = building.kind.fixed_side() {
                let depth = building.kind.depth();
                // DAT 199 is a one-tile trap.
                (w == side && h == depth)
                    || (building.kind == BuildingKind::FishTrap && (w, h) == (1, 1))
                    || (building.kind.is_gate() && w == depth && h == side)
            } else {
                (1..=8).contains(&w) && (1..=8).contains(&h)
            }
    };
    if !footprint_ok {
        return Some("building.footprint_matches_kind");
    }
    if building.progress_permille > 1000 || complete != (building.progress_permille == 1000) {
        return Some("building.progress_matches_construction");
    }
    if building.max_hp == 0 {
        return Some("building.max_hp_positive");
    }
    if building.hp > building.max_hp {
        return Some("building.hp_at_most_max_hp");
    }
    if matches!(building.kind, BuildingKind::Farm | BuildingKind::FishTrap)
        != building.food_remaining.is_some()
    {
        return Some("building.food_remaining_farm_only");
    }
    let queue = &building.production_queue;
    let mut previous_id = 0;
    let mut technologies = 0;
    if queue.len() > MAX_PRODUCTION_QUEUE
        || (!complete && !queue.is_empty())
        || queue.iter().enumerate().any(|(index, entry)| {
            let valid_kind = match entry.kind {
                ProductionKind::Unit(unit) => trains(building.kind, unit),
                ProductionKind::Technology(tech) => {
                    let unique = technologies & tech.bit() == 0;
                    technologies |= tech.bit();
                    unique && tech.producer().is_none_or(|site| building.kind == site)
                }
            };
            let ordered = entry.id > previous_id;
            previous_id = entry.id;
            !valid_kind
                || !ordered
                || entry.total_ticks == 0
                || entry.progress_ticks > entry.total_ticks
                || (index > 0 && entry.progress_ticks != 0)
        })
    {
        return Some("building.production_queue");
    }
    None
}

fn hunting_rule(unit: &UnitState) -> bool {
    !matches!(unit.task, UnitTask::Hunting | UnitTask::Shepherding)
        || (unit.kind == UnitKind::Villager
            && unit
                .carried
                .is_none_or(|load| load.kind == ResourceKind::Food)
            && unit.gathering.is_none_or(|kind| kind == ResourceKind::Food))
}
fn carried_rule(unit: &UnitState) -> bool {
    unit.carried.is_none_or(|load| {
        load.amount > 0
            && match unit.kind {
                // Hunters start at 35; DAT carry upgrades ceil to 67.
                // A stopped hunter keeps that food even without a job.
                UnitKind::Villager => {
                    let limit = if load.kind == ResourceKind::Food {
                        67
                    } else {
                        21
                    };
                    load.amount <= limit
                }
                // 15 base, 15 Dravidian bonus, 5 each from Fishing Lines and Gillnets.
                UnitKind::FishingShip => load.kind == ResourceKind::Food && load.amount <= 40,
                _ => false,
            }
    })
}

/// The first rule `unit` breaks.
pub(crate) fn unit_rule(unit: &UnitState) -> Option<&'static str> {
    let alive = unit.hp > 0;
    // Seat-defined land classes are checked by the simulation when it
    // promotes a soldier. The wire has no seat catalogue.
    if unit.sergeant && unit.kind != UnitKind::Engineer && !unit.kind.may_lead_company() {
        return Some("unit.sergeant");
    }
    if unit
        .home_castle
        .is_some_and(|id| !(unit.kind == UnitKind::Captain && alive && id != unit.id))
    {
        return Some("unit.home_castle");
    }
    if unit.managed_by.is_some_and(|id| {
        !(matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip) && alive && id != unit.id)
    }) {
        return Some("unit.managed_by");
    }
    if unit.commanded_by.is_some_and(|id| {
        id == unit.id
            || !alive
            || matches!(
                unit.kind,
                UnitKind::Villager
                    | UnitKind::Vassal
                    | UnitKind::Steward
                    | UnitKind::Governor
                    | UnitKind::Abbot
                    | UnitKind::Ranger
                    | UnitKind::Admiral
                    | UnitKind::Merchant
                    | UnitKind::King
                    | UnitKind::Pioneer
                    | UnitKind::Chancellor
                    | UnitKind::Marshal
                    | UnitKind::HighAdmiral
                    | UnitKind::Spymaster
                    | UnitKind::HighChaplain
                    | UnitKind::MasterOfCoin
                    | UnitKind::Captain
                    | UnitKind::General
                    | UnitKind::Monk
            )
            || unit.kind.is_naval()
    }) {
        return Some("unit.commanded_by");
    }
    if unit.general().is_some_and(|g| {
        let n = g.armies.iter().flatten().count();
        unit.kind != UnitKind::General
            || !alive
            || usize::from(g.wanted) > aoe_core::GENERAL_ARMIES
            || !aoe_core::general_roster_fits(n, usize::from(g.queued) + usize::from(g.released))
            || (g.released > 0 && n + usize::from(g.queued) < usize::from(g.wanted))
            || (g.queued > 0 && n + usize::from(g.queued) > usize::from(g.wanted))
            || matches!(g.order, Some(aoe_core::GeneralOrder::Form { captains, .. }) if captains != g.wanted)
            || g.order.is_some_and(|o| {
                !o.valid_for(unit.player) || o.destination().is_some_and(|p| p.x < 0 || p.y < 0)
            })
            || g.armies.iter().enumerate().any(|(i, a)| {
                a.is_some_and(|a| {
                    i >= n || a.soldiers > 200
                        || a.captain == unit.id
                        || g.armies[..i]
                            .iter()
                            .flatten()
                            .any(|b| b.captain == a.captain)
                })
            })
    }) {
        return Some("unit.general");
    }
    if unit.captain().is_some_and(|g| {
        let (crews, fighting) =
            g.companies
                .iter()
                .flatten()
                .fold((0, 0), |(crews, fighting), c| {
                    if c.kind == crate::CompanyKind::Engineers {
                        (crews + 1, fighting)
                    } else {
                        (crews, fighting + 1)
                    }
                });
        !(unit.kind == UnitKind::Captain
            && alive
            && g.army_size <= 201
            && crate::CompanyKind::roster_fits(fighting, crews)
            && g.mix.iter().all(|&share| share <= 100)
            && g.counts.iter().map(|&n| usize::from(n)).sum::<usize>() <= 200
            && g.companies
                .iter()
                .flatten()
                .map(|s| u16::from(s.size))
                .sum::<u16>()
                == g.army_size
            && g.companies.iter().enumerate().all(|(n, s)| {
                s.is_none_or(|s| {
                    s.size > 0
                        && s.size <= s.kind.capacity()
                        && s.leader != unit.id
                        && !g.companies[..n]
                            .iter()
                            .flatten()
                            .any(|old| old.leader == s.leader)
                })
            }))
    }) {
        return Some("unit.captain");
    }
    if unit.cargo_count() > unit.transport_capacity()
        || (unit.cargo != 0 && !(unit.kind == UnitKind::TransportShip && alive))
    {
        return Some("unit.cargo_count");
    }
    if unit.facing >= 8 {
        return Some("unit.facing");
    }
    if !automation::valid_auto_scout(unit) {
        return Some("unit.auto_scout");
    }
    if unit.max_hp == 0 {
        return Some("unit.max_hp_positive");
    }
    if unit.hp > unit.max_hp {
        return Some("unit.hp_at_most_max_hp");
    }
    if unit.death_tick.is_some() && alive {
        return Some("unit.death_tick_only_when_dead");
    }
    if unit.native_action.is_some_and(|action| match action {
        super::super::NativeAction::TrebuchetTransform(until) => {
            !alive
                || !matches!(unit.kind, UnitKind::Trebuchet | UnitKind::TrebuchetUnpacked)
                || unit.moving
                || unit.planning
                || until.0 == 0
        }
        super::super::NativeAction::AttackStarted(start) => {
            !alive || !matches!(unit.task, UnitTask::Attacking | UnitTask::Hunting) || start.0 == 0
        }
    }) {
        return Some("unit.native_action");
    }
    if unit
        .death_hunt
        .is_some_and(|_| alive || unit.kind != UnitKind::Villager)
    {
        return Some("unit.death_hunt");
    }
    if unit
        .hunt_target
        .is_some_and(|id| unit.kind != UnitKind::Villager || id == unit.id)
    {
        return Some("unit.hunt_target");
    }
    if alive == (unit.task == UnitTask::Dying) {
        return Some("unit.dying_iff_no_hp");
    }
    if !alive && unit.attack_target.is_some() {
        return Some("unit.attack_target_when_dead");
    }
    if !hunting_rule(unit) {
        return Some("unit.hunting_task");
    }
    if unit.gathering.is_some_and(|kind| {
        !(unit.kind == UnitKind::Villager
            || (unit.kind == UnitKind::FishingShip && kind == ResourceKind::Food))
    }) {
        return Some("unit.gathering");
    }
    if !carried_rule(unit) {
        return Some("unit.carried");
    }
    if unit.task == UnitTask::Fishing
        && !(matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            && unit.gathering == Some(ResourceKind::Food))
    {
        return Some("unit.fishing_task");
    }
    None
}

impl UnitState {
    pub fn cargo_count(&self) -> u8 {
        self.cargo.to_le_bytes()[0]
    }

    pub fn transport_capacity(&self) -> u8 {
        self.cargo.to_le_bytes()[1]
    }
}
