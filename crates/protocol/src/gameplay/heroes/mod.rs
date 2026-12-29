//! Owner-only cards of the field heroes (docs/hierarchy/spec.md section 3): units that lead
//! a crew wherever it goes and carry their card on their own unit state.
use aoe_core::{EntityId, TileCoord};
use serde::{Deserialize, Serialize};

/// What an Abbot was last told to do.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbbotIntent {
    /// Follow a General so the crew heals its army.
    AttachGeneral(EntityId),
    /// Stand in the town at a place and fetch relics for its Monastery.
    AttachTown(TileCoord),
    /// Fetch relics around where the Abbot stands.
    CollectRelics,
}

/// The card of an Abbot: its crew against the design capacity of ten monks, the relics the
/// crew carries, and whether the King holds its intent (no intent is its own judgement).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AbbotStatus {
    pub crew: u8,
    pub carrying: u8,
    pub held_by_king: bool,
    pub intent: Option<AbbotIntent>,
}

/// What a Ranger was last told to do.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RangerIntent {
    /// Walk the crew around a place to find what is there.
    Sweep(TileCoord),
    /// Stand the crew on posts around a place.
    Watch(TileCoord),
}

/// The card of a Ranger: its crew against the design capacity of eight scouts, the enemy
/// units the crew sees now, where an enemy was last seen, and whether the King holds its
/// intent (no intent is its own judgement).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RangerStatus {
    pub spies: u8,
    pub watches: [Option<(aoe_core::PlayerId, TileCoord, u32)>; 2],
    pub crew: u8,
    pub sighted: u8,
    pub last_sighting: Option<TileCoord>,
    pub held_by_king: bool,
    pub intent: Option<RangerIntent>,
}

/// The most monks an Abbot leads.
pub const MAX_ABBOT_CREW: u8 = 10;

/// The most scouts a Ranger leads.
pub const MAX_RANGER_CREW: u8 = 8;

/// The most field-hero cards one player's state carries.
pub const MAX_FIELD_HEROES: usize = 512;

/// The card of one field hero of the viewing player.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FieldHero {
    pub id: EntityId,
    pub card: HeroCard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HeroCard {
    Abbot(AbbotStatus),
    Ranger(RangerStatus),
}

impl FieldHero {
    fn valid(&self) -> bool {
        match self.card {
            HeroCard::Abbot(card) => card.valid(),
            HeroCard::Ranger(card) => card.valid(),
        }
    }
}

/// The cards are bounded, in id order, one per hero, and each within its design capacity.
/// A report lists at most the first `MAX_FIELD_HEROES` heroes in id order.
pub fn limited_heroes(mut heroes: Vec<FieldHero>) -> Vec<FieldHero> {
    heroes.truncate(MAX_FIELD_HEROES);
    heroes
}

pub(crate) fn heroes_valid(heroes: &[FieldHero]) -> bool {
    heroes.len() <= MAX_FIELD_HEROES
        && heroes.windows(2).all(|pair| pair[0].id < pair[1].id)
        && heroes.iter().all(FieldHero::valid)
}

pub(crate) fn bounded_heroes<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<FieldHero>, D::Error> {
    super::economy::bounded::<D, _, MAX_FIELD_HEROES>(d)
}

impl RangerStatus {
    pub(crate) fn valid(&self) -> bool {
        self.spies <= 2
            && self.watches.iter().flatten().count() <= usize::from(self.spies)
            && self
                .watches
                .iter()
                .flatten()
                .all(|(_, tile, _)| tile.checked().is_ok())
            && self.crew <= MAX_RANGER_CREW
            && (self.intent.is_some() || !self.held_by_king)
            && self.last_sighting.is_none_or(|at| at.checked().is_ok())
            && match self.intent {
                Some(RangerIntent::Sweep(at) | RangerIntent::Watch(at)) => at.checked().is_ok(),
                None => true,
            }
    }
}

impl AbbotStatus {
    pub(crate) fn valid(&self) -> bool {
        self.crew <= MAX_ABBOT_CREW
            && self.carrying <= self.crew
            && (self.intent.is_some() || !self.held_by_king)
            && match self.intent {
                Some(AbbotIntent::AttachTown(at)) => at.checked().is_ok(),
                _ => true,
            }
    }
}
