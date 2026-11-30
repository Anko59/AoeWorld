//! A reason accompanies every disabled research/training action. Numeric codes
//! feed the DOM alongside enable flags; costs and prerequisites use game tables.
use super::{rules, stock};
use aoe_core::PlayerId;
use aoe_protocol::{
    Age, BuildingKind, ConstructionState, GameplayBuildingState, GameplayPlayerState, Stockpile,
    Tech, UnitKind,
};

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
            return aoe_simulation::BuildingKind::from_code(kind as u8)
                .and_then(|kind| native.as_ref()?.owner()?.building(kind))
                .is_some_and(|row| {
                    age as u8 >= row.age as u8
                        && row.required.is_none_or(|tech| researched & tech.bit() != 0)
                        && super::affordable(stockpile, stock(row.cost))
                });
        }
        let mut cost = stock(rules(kind).cost);
        cost.wood = cost.wood.saturating_mul(count);
        cost.stone = cost.stone.saturating_mul(count);
        super::build_enabled(kind, stockpile, self.completed, age)
            && super::affordable(stockpile, cost)
    }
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
    // A line exposes only its next technology; a completed step disappears.
    // Age advancement uses an age prerequisite rather than requires_tech.
    if ((r.tech == Tech::CastleAge as u8 || r.tech == Tech::ImperialAge as u8)
        && (p.age as u8) < r.age)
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
    if (p.age as u8) < r.age {
        return if r.age == aoe_simulation::Age::Imperial as u8 {
            Availability::RequiresImperial
        } else if r.age == aoe_simulation::Age::Castle as u8 {
            Availability::RequiresCastle
        } else {
            Availability::RequiresFeudal
        };
    }
    if duplicate {
        return Availability::ResearchBusy;
    }
    if b.production_queue.len() >= aoe_protocol::MAX_PRODUCTION_QUEUE {
        return Availability::QueueFull;
    }
    if (completed & r.building_kinds).count_ones() < u32::from(r.building_count) {
        return Availability::Requirement;
    }
    cost(p.stockpile, stock(r.cost))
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
        .is_some_and(|site| site.trains(kind as u8))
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
    ready_to_train(b, p, unit.age, stock_training_cost(kind, &rules))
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

pub(crate) fn training_cost(kind: UnitKind) -> Option<Stockpile> {
    if kind.is_imported() {
        let native = super::content::native_roster()?;
        let row = native
            .owner()?
            .unit(aoe_simulation::UnitKind::from_code(kind as u8)?)?;
        return unit_training_cost(row.combat);
    }
    stock_training_cost(kind, &super::content::menu_rules())
}

fn stock_training_cost(
    kind: UnitKind,
    rules: &aoe_simulation::BrowserContent,
) -> Option<Stockpile> {
    unit_training_cost(rules.units[kind as usize].combat).or_else(|| {
        (kind == UnitKind::Villager).then_some(Stockpile {
            food: rules.villager_food,
            ..Default::default()
        })
    })
}

fn unit_training_cost(unit: aoe_simulation::UnitCombat) -> Option<Stockpile> {
    unit.training.map(|t| Stockpile {
        food: t.cost.food,
        wood: t.cost.wood,
        gold: t.cost.gold,
        stone: t.cost.stone,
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
    let kind_id = aoe_simulation::UnitKind::from_code(kind as u8)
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
    ready_to_train(site, p, unit.age as u8, unit_training_cost(unit.combat))
}
