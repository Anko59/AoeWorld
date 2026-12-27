//! Typed Python values for the same orders used by guest programs and the page.
use aoe_sdk::{DealAction, DealTerms, DiplomaticStance, EntityId, Order, PlayerId};
use pyo3::{exceptions::PyValueError, prelude::*};

type Resources = (u32, u32, u32, u32);

#[pyclass(frozen, get_all, module = "aoeworld")]
#[derive(Clone)]
pub struct DealClauses {
    domains: Vec<u32>,
    provinces: Vec<u32>,
    resources: Resources,
}

#[pymethods]
impl DealClauses {
    #[new]
    #[pyo3(signature = (domains=None, provinces=None, resources=(0, 0, 0, 0)))]
    fn new(domains: Option<Vec<u32>>, provinces: Option<Vec<u32>>, resources: Resources) -> Self {
        Self {
            domains: domains.unwrap_or_default(),
            provinces: provinces.unwrap_or_default(),
            resources,
        }
    }
}

impl From<&aoe_sdk::DealClauses> for DealClauses {
    fn from(side: &aoe_sdk::DealClauses) -> Self {
        Self {
            domains: side.domains.iter().map(|id| id.0).collect(),
            provinces: side.provinces.iter().map(|id| id.0).collect(),
            resources: side.resources.into(),
        }
    }
}

fn clauses(side: Option<&DealClauses>) -> aoe_sdk::DealClauses {
    side.map_or_else(Default::default, |s| aoe_sdk::DealClauses {
        domains: s.domains.iter().copied().map(EntityId).collect(),
        provinces: s.provinces.iter().copied().map(EntityId).collect(),
        resources: s.resources.into(),
    })
}

pub fn proposal(
    give: Option<&DealClauses>,
    want: Option<&DealClauses>,
    truce_seconds: u32,
    stance: Option<&str>,
) -> PyResult<DealAction> {
    let stance = match stance {
        None => None,
        Some("ally") => Some(DiplomaticStance::Ally),
        Some("neutral") => Some(DiplomaticStance::Neutral),
        Some("enemy") => Some(DiplomaticStance::Enemy),
        _ => return Err(PyValueError::new_err("expected ally, neutral or enemy")),
    };
    let action = DealAction::Offer(DealTerms {
        give: clauses(give),
        want: clauses(want),
        truce_seconds,
        stance,
    });
    if !action.valid() {
        return Err(PyValueError::new_err("invalid deal terms"));
    }
    Ok(action)
}

pub fn order(player: u16, action: DealAction) -> Order {
    Order::Deal { player: PlayerId(player), action }
}

#[pyclass(frozen, get_all, module = "aoeworld")]
#[derive(Clone)]
pub struct OpenDeal {
    id: u32,
    sender: u16,
    recipient: u16,
    give: DealClauses,
    want: DealClauses,
    truce_seconds: u32,
    stance: Option<&'static str>,
    seconds_left: u32,
    domain_counts: (u32, u32),
}

impl From<&aoe_sdk::OpenDeal> for OpenDeal {
    fn from(offer: &aoe_sdk::OpenDeal) -> Self {
        Self {
            id: offer.id,
            sender: offer.from.0,
            recipient: offer.to.0,
            give: (&offer.terms.give).into(),
            want: (&offer.terms.want).into(),
            truce_seconds: offer.terms.truce_seconds,
            stance: offer.terms.stance.map(|stance| match stance {
                DiplomaticStance::Enemy => "enemy",
                DiplomaticStance::Neutral => "neutral",
                DiplomaticStance::Ally => "ally",
            }),
            seconds_left: offer.seconds_left,
            domain_counts: offer.domain_counts.into(),
        }
    }
}

#[pyclass(frozen, get_all, module = "aoeworld")]
#[derive(Clone)]
pub struct DealSeat {
    id: u32,
    tile: (i32, i32),
    governor: Option<u32>,
    from_capital: Option<u32>,
    people: Option<u32>,
}

impl From<&aoe_sdk::DealSeat> for DealSeat {
    fn from(seat: &aoe_sdk::DealSeat) -> Self {
        Self {
            id: seat.id.0,
            tile: (seat.tile.x, seat.tile.y),
            governor: seat.governor.map(|id| id.0),
            from_capital: seat.from_capital,
            people: seat.people,
        }
    }
}
