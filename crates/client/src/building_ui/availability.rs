//! A reason accompanies every disabled research/training action. Numeric codes
//! feed the DOM alongside enable flags; costs and prerequisites use game tables.
use super::{rules, stock};
use aoe_core::PlayerId;
use aoe_protocol::{
    Age, BuildingKind, ConstructionState, GameplayBuildingState, GameplayPlayerState,
    ResearchDiscount, Stockpile, Tech, UnitKind,
};
use aoe_simulation as sim;
use sim::civilisation::{PriceTarget, unit_production_price};

/// Inputs shared by every build button during one synchronous HUD update.
/// Own the small player values; never retain a client/world cache across updates.
pub(crate) struct BuildMenu {
    player: Option<(Stockpile, Age, u128)>,
    completed: u32,
    builders: bool,
    /// Fishing Ships are selected: they alone build Fish Traps.
    ships: bool,
}

impl BuildMenu {
    pub(crate) fn new(
        player: Option<&GameplayPlayerState>,
        completed: u32,
        builders: bool,
        ships: bool,
    ) -> Self {
        Self {
            player: player.map(|p| (p.stockpile, p.age, p.researched)),
            completed,
            builders,
            ships,
        }
    }

    pub(crate) fn enabled(&self, kind: BuildingKind, count: u32) -> bool {
        let capable = if kind == BuildingKind::FishTrap {
            self.ships
        } else {
            self.builders
        };
        let Some((stockpile, age, researched)) = self.player.filter(|_| capable) else {
            return false;
        };
        if kind.is_imported() {
            let native = super::content::native_roster();
            return sim::BuildingKind::from_code(kind as u8)
                .and_then(|kind| {
                    let seat = native.as_ref()?.owner()?;
                    Some((kind, seat, seat.building(kind)?))
                })
                .is_some_and(|(kind, seat, row)| {
                    age as u8 >= row.age as u8
                        && row.required.is_none_or(|tech| researched & tech.bit() != 0)
                        && super::affordable(
                            stockpile,
                            stock(seat.prices().price(
                                PriceTarget::Building(kind),
                                researched,
                                row.cost,
                            )),
                        )
                });
        }
        stock_build_enabled(kind, stockpile, self.completed, age, researched, count)
    }
}

/// Whether the age and the buildings `kind` needs are there, whatever it costs.
pub(crate) fn unlocked(kind: BuildingKind, completed: u32, age: Age) -> bool {
    let rule = rules(kind);
    rule.buildable
        && age as u8 >= rule.age
        && rule
            .requires
            .is_none_or(|required| completed & (1 << required as u8) != 0)
}

pub(super) fn stock_build_enabled(
    kind: BuildingKind,
    stockpile: Stockpile,
    completed: u32,
    age: Age,
    researched: u128,
    count: u32,
) -> bool {
    if !unlocked(kind, completed, age) {
        return false;
    }
    let rule = rules(kind);
    let Some(native) = sim::BuildingKind::from_code(kind as u8) else {
        return false;
    };
    let cost = building_price(native, rule.cost, researched);
    let price = Stockpile {
        food: cost.food.saturating_mul(count),
        wood: cost.wood.saturating_mul(count),
        gold: cost.gold.saturating_mul(count),
        stone: cost.stone.saturating_mul(count),
    };
    super::affordable(stockpile, price)
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Availability {
    Unavailable,
    Ready,
    RequiresFeudal,
    Researched,
    ResearchBusy,
    Food,
    Wood,
    Gold,
    Stone,
    QueueFull,
    Construction,
    Requirement,
    NotOwner,
    RequiresCastle,
    UniqueUnit,
    RequiresImperial,
}
impl Availability {
    pub(crate) fn number(self) -> f64 {
        self as u8 as f64
    }
}

pub(crate) fn cost(have: Stockpile, need: Stockpile) -> Availability {
    if have.food < need.food {
        Availability::Food
    } else if have.wood < need.wood {
        Availability::Wood
    } else if have.gold < need.gold {
        Availability::Gold
    } else if have.stone < need.stone {
        Availability::Stone
    } else {
        Availability::Ready
    }
}

fn owned_complete(b: &GameplayBuildingState, owner: PlayerId) -> Option<Availability> {
    if b.player != owner {
        Some(Availability::NotOwner)
    } else if b.construction != ConstructionState::Complete {
        Some(Availability::Construction)
    } else {
        None
    }
}

pub(crate) fn research(
    b: &GameplayBuildingState,
    player: Option<&GameplayPlayerState>,
    owner: PlayerId,
    completed: u32,
    duplicate: bool,
    r: &aoe_simulation::BrowserTech,
) -> Availability {
    if !r.available || r.building != b.kind as u8 {
        return Availability::Unavailable;
    }
    if let Some(reason) = owned_complete(b, owner) {
        return reason;
    }
    let Some(p) = player else {
        return Availability::NotOwner;
    };
    if p.researched & (1_u128 << r.tech) != 0 {
        return Availability::Researched;
    }
    if (p.age as u8) < r.age
        || (completed & r.building_kinds).count_ones() < u32::from(r.building_count)
        || r.counted_prerequisites.map_or_else(
            || {
                r.requires_tech
                    .is_some_and(|tech| p.researched & (1_u128 << tech) == 0)
            },
            |req| (p.researched & req.technologies).count_ones() < u32::from(req.required),
        )
    {
        return Availability::Unavailable;
    }
    if duplicate {
        return Availability::ResearchBusy;
    }
    if b.production_queue.len() >= aoe_protocol::MAX_PRODUCTION_QUEUE {
        return Availability::QueueFull;
    }
    cost(
        p.stockpile,
        stock(research_price_with_discount(
            r,
            p.researched,
            &p.research_discounts,
        )),
    )
}

/// Civilisation price of a technology at `researched`, before diffusion.
pub(crate) fn research_price(tech: &sim::BrowserTech, researched: u128) -> sim::Stockpile {
    super::content::native_roster()
        .as_ref()
        .and_then(|view| view.owner())
        .zip(sim::Tech::from_code(tech.tech))
        .map_or(tech.cost, |(seat, id)| {
            seat.prices().research_price(id, researched, tech.cost)
        })
}

/// What the viewer pays to research `tech`: the civilisation price less the
/// diffusion discount the server reports for the viewer (`research_discounts`).
pub(crate) fn research_price_with_discount(
    tech: &sim::BrowserTech,
    researched: u128,
    discounts: &[ResearchDiscount],
) -> sim::Stockpile {
    discounted(research_price(tech, researched), discounts, tech.tech)
}

/// `price` less the diffusion discount the viewer has on the technology with
/// wire code `tech` (the protocol and simulation enums share their codes).
pub(crate) fn discounted(
    price: sim::Stockpile,
    discounts: &[ResearchDiscount],
    tech: u8,
) -> sim::Stockpile {
    let percent = discounts
        .iter()
        .find(|discount| discount.tech as u8 == tech)
        .map_or(0, |discount| discount.percent);
    sim::diffused_price(price, percent)
}

pub(crate) fn training(
    b: &GameplayBuildingState,
    player: Option<&GameplayPlayerState>,
    owner: PlayerId,
    kind: UnitKind,
) -> Availability {
    if kind.is_imported() {
        return native_training(b, player, owner, kind);
    }
    let rules = super::content::menu_rules();
    let unit = &rules.units[kind as usize];
    if !rules
        .buildings
        .get(b.kind as usize)
        .is_some_and(|site| site.trains(kind as u16))
    {
        return Availability::Unavailable;
    }
    if let Some(reason) = owned_complete(b, owner) {
        return reason;
    }
    let Some(p) = player else {
        return Availability::NotOwner;
    };
    if unit.superseded(p.researched)
        || unit
            .requires_tech
            .is_some_and(|t| p.researched & (1_u128 << t) == 0)
    {
        return Availability::Unavailable;
    }
    ready_to_train(
        b,
        p,
        unit.age,
        stock_training_cost(kind, &rules, p.researched),
    )
}

#[inline(never)]
fn ready_to_train(
    site: &GameplayBuildingState,
    player: &GameplayPlayerState,
    age: u8,
    need: Option<Stockpile>,
) -> Availability {
    if (player.age as u8) < age {
        return age_reason(age);
    }
    if site.production_queue.len() >= aoe_protocol::MAX_PRODUCTION_QUEUE {
        return Availability::QueueFull;
    }
    need.map_or(Availability::Unavailable, |need| {
        cost(player.stockpile, need)
    })
}

pub(crate) fn training_cost(kind: UnitKind, researched: u128) -> Option<Stockpile> {
    let native_kind = sim::UnitKind::from_code(kind as u16)?;
    if kind.is_imported() {
        let native = super::content::native_roster()?;
        let owner = native.owner()?;
        let base = owner.unit(native_kind)?.combat.training?.cost.into();
        return Some(stock(unit_production_price(
            Some(owner.prices()),
            native_kind,
            researched,
            base,
        )));
    }
    stock_training_cost(kind, &super::content::menu_rules(), researched)
}

fn stock_training_cost(
    kind: UnitKind,
    rules: &aoe_simulation::BrowserContent,
    researched: u128,
) -> Option<Stockpile> {
    let native = super::content::native_roster();
    let prices = native
        .as_ref()
        .and_then(|catalog| catalog.owner())
        .map(|seat| seat.prices());
    let native_kind = sim::UnitKind::from_code(kind as u16)?;
    let base = rules.units[kind as usize].combat.training?.cost.into();
    Some(stock(unit_production_price(
        prices,
        native_kind,
        researched,
        base,
    )))
}

/// What the owner pays for one building of `kind` with these techs.
pub(crate) fn price(kind: BuildingKind, researched: u128) -> Stockpile {
    let cost = rules(kind).cost;
    stock(
        sim::BuildingKind::from_code(kind as u8)
            .map_or(cost, |native| building_price(native, cost, researched)),
    )
}

pub(crate) fn building_price(
    kind: sim::BuildingKind,
    base: sim::Stockpile,
    researched: u128,
) -> sim::Stockpile {
    let native = super::content::native_roster();
    native
        .as_ref()
        .and_then(|catalog| catalog.owner())
        .map_or(base, |seat| {
            seat.prices()
                .price(PriceTarget::Building(kind), researched, base)
        })
}

pub(crate) fn primary_training(
    b: &GameplayBuildingState,
    player: Option<&GameplayPlayerState>,
) -> Option<UnitKind> {
    Some(match b.kind {
        aoe_protocol::BuildingKind::Barracks => {
            if player.is_some_and(|p| p.researched & Tech::Champion.bit() != 0) {
                UnitKind::Champion
            } else if player.is_some_and(|p| p.researched & Tech::TwoHandedSwordsman.bit() != 0) {
                UnitKind::TwoHandedSwordsman
            } else if player.is_some_and(|p| p.researched & Tech::LongSwordsman.bit() != 0) {
                UnitKind::LongSwordsman
            } else if player.is_some_and(|p| p.researched & Tech::ManAtArms.bit() != 0) {
                UnitKind::ManAtArms
            } else {
                UnitKind::Militia
            }
        }
        aoe_protocol::BuildingKind::Dock => UnitKind::FishingShip,
        aoe_protocol::BuildingKind::TownCenter => UnitKind::Villager,
        _ => return None,
    })
}

pub(crate) fn age_reason(age: u8) -> Availability {
    match age {
        3 => Availability::RequiresImperial,
        2 => Availability::RequiresCastle,
        _ => Availability::RequiresFeudal,
    }
}

fn native_training(
    site: &GameplayBuildingState,
    player: Option<&GameplayPlayerState>,
    owner: PlayerId,
    kind: UnitKind,
) -> Availability {
    let catalog = super::content::native_roster();
    let Some(rules) = catalog.as_ref().and_then(|catalog| catalog.owner()) else {
        return Availability::Unavailable;
    };
    let kind_id = aoe_simulation::UnitKind::from_code(kind as u16)
        .unwrap_or(aoe_simulation::UnitKind::Villager);
    let Some(unit) = rules.unit(kind_id) else {
        return Availability::Unavailable;
    };
    let Some(location) = unit
        .training_sites
        .iter()
        .find(|(kind, _)| *kind as u8 == site.kind as u8)
    else {
        return Availability::Unavailable;
    };
    if let Some(reason) = owned_complete(site, owner) {
        return reason;
    }
    let Some(p) = player else {
        return Availability::NotOwner;
    };
    if [unit.required, location.1]
        .into_iter()
        .flatten()
        .any(|tech| p.researched & tech.bit() == 0)
        || unit
            .counted_prerequisites
            .is_some_and(|req| !req.met(p.researched))
        || rules
            .automatic
            .iter()
            .any(|(kind, requirement)| *kind == kind_id && requirement.met(p.researched))
        || p.researched & unit.superseded_by != 0
    {
        return Availability::Unavailable;
    }
    let price = unit.combat.training.map(|training| {
        stock(unit_production_price(
            Some(rules.prices()),
            kind_id,
            p.researched,
            training.cost.into(),
        ))
    });
    ready_to_train(site, p, unit.age as u8, price)
}
