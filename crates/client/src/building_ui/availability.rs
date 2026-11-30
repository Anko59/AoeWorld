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
    player: Option<(Stockpile, Age)>,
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
            player: player.map(|p| (p.stockpile, p.age)),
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
        let Some((stockpile, age)) = self.player.filter(|_| capable) else {
            return false;
        };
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
    let rules = super::content::menu_rules();
    let unit = &rules.units[kind as usize];
    if !rules.buildings[b.kind as usize].trains(kind as u8) {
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
    if (p.age as u8) < unit.age {
        return if unit.age == aoe_simulation::Age::Imperial as u8 {
            Availability::RequiresImperial
        } else if unit.age == aoe_simulation::Age::Castle as u8 {
            Availability::RequiresCastle
        } else {
            Availability::RequiresFeudal
        };
    }
    if b.production_queue.len() >= aoe_protocol::MAX_PRODUCTION_QUEUE {
        return Availability::QueueFull;
    }
    let Some(need) = training_cost(kind) else {
        return Availability::Unavailable;
    };
    cost(p.stockpile, need)
}

pub(crate) fn training_cost(kind: UnitKind) -> Option<Stockpile> {
    let rules = super::content::menu_rules();
    let unit = &rules.units[kind as usize];
    unit.combat
        .training
        .map(|t| Stockpile {
            food: t.cost.food,
            wood: t.cost.wood,
            gold: t.cost.gold,
            stone: t.cost.stone,
        })
        .or_else(|| {
            (kind == UnitKind::Villager).then_some(Stockpile {
                food: rules.villager_food,
                ..Default::default()
            })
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
