//! An exchange between two realms. Land is named by a seat or a seated Governor.
//! Empty vectors and zero amounts mean that the side promises none of that item.
use crate::{DiplomaticStance, EntityId, PlayerId, TileCoord};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, SeqAccess, Visitor},
};
use std::fmt;

pub const MAX_TRUCE_SECONDS: u32 = 24 * 60 * 60;
pub const MAX_LISTED_SEATS: usize = 16_384;
pub const DEAL_SECONDS: u32 = 120;
const DOMAINS: usize = 64;
const PROVINCES: usize = 16;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealClauses {
    #[serde(deserialize_with = "domains")]
    pub domains: Vec<EntityId>,
    #[serde(deserialize_with = "provinces")]
    pub provinces: Vec<EntityId>,
    /// Food, wood, gold, stone.
    pub resources: [u32; 4],
}

impl DealClauses {
    /// Each named province has at least one seat, its Governor's.
    pub fn valid_domain_count(&self, count: usize) -> bool {
        if self.provinces.is_empty() {
            count == self.domains.len()
        } else {
            count >= self.domains.len() + self.provinces.len()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealTerms {
    /// Always from the point of view of the player making this offer.
    pub give: DealClauses,
    pub want: DealClauses,
    /// Zero leaves any current truce alone.
    pub truce_seconds: u32,
    /// Both realms adopt this stance.
    pub stance: Option<DiplomaticStance>,
}

impl DealTerms {
    pub fn valid(&self) -> bool {
        let sides = [&self.give, &self.want];
        if self.truce_seconds > MAX_TRUCE_SECONDS
            || self.truce_seconds > 0 && self.stance == Some(DiplomaticStance::Enemy)
            || sides
                .iter()
                .any(|side| side.domains.len() > DOMAINS || side.provinces.len() > PROVINCES)
            || self == &Self::default()
        {
            return false;
        }
        let mut seen = std::collections::BTreeSet::new();
        sides
            .into_iter()
            .flat_map(|side| side.domains.iter().chain(&side.provinces))
            .all(|id| seen.insert(*id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DealAction {
    /// Sending terms back replaces the offer with a fresh identity.
    Offer(DealTerms),
    Accept {
        offer: u32,
    },
    Refuse {
        offer: u32,
    },
    Withdraw {
        offer: u32,
    },
    /// Request a list of seats visible to this player.
    Seats,
}

impl DealAction {
    pub fn valid(&self) -> bool {
        match self {
            Self::Offer(terms) => terms.valid(),
            Self::Seats => true,
            Self::Accept { offer } | Self::Refuse { offer } | Self::Withdraw { offer } => {
                *offer != 0
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DealOutcome {
    Offered,
    Countered,
    Accepted,
    Refused,
    Withdrawn,
    Expired,
    Invalidated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealSeat {
    pub id: EntityId,
    pub tile: TileCoord,
    pub governor: Option<EntityId>,
    /// Tiles in a straight line from the asker's capital; `None` without one.
    pub from_capital: Option<u32>,
    /// Workers living in the town's domain; told only about one's own towns.
    pub people: Option<u32>,
}

impl DealSeat {
    /// The complete answer to one query must fit one diplomacy message.
    pub fn valid_list(seats: &[Self]) -> bool {
        seats.len() <= MAX_LISTED_SEATS
            && seats.windows(2).all(|pair| pair[0].id < pair[1].id)
            && seats.iter().all(|s| s.tile.checked().is_ok())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenDeal {
    pub id: u32,
    pub from: PlayerId,
    pub to: PlayerId,
    pub terms: DealTerms,
    pub seconds_left: u32,
    /// Domain counts after expanding provinces, in give, want order.
    pub domain_counts: [u32; 2],
}

fn domains<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<EntityId>, D::Error> {
    d.deserialize_seq(Land::<DOMAINS>)
}

fn provinces<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<EntityId>, D::Error> {
    d.deserialize_seq(Land::<PROVINCES>)
}

struct Land<const N: usize>;
impl<'de, const N: usize> Visitor<'de> for Land<N> {
    type Value = Vec<EntityId>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at most {N} land references")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        if seq.size_hint().is_some_and(|len| len > N) {
            return Err(A::Error::custom("too many land references"));
        }
        let mut ids = Vec::new();
        while let Some(id) = seq.next_element()? {
            if ids.len() == N {
                return Err(A::Error::custom("too many land references"));
            }
            ids.push(id);
        }
        Ok(ids)
    }
}
