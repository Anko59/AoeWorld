use super::*;
pub use aoe_core::{DealAction, DealClauses, DealOutcome, DealSeat, DealTerms, OpenDeal};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ListedSeats {
    pub player: PlayerId,
    #[serde(deserialize_with = "bounded_domains")]
    pub seats: Vec<DealSeat>,
}

fn bounded_domains<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DealSeat>, D::Error> {
    bounded::<D, _, { crate::MAX_ECONOMY_BUILDINGS }>(d)
}

pub(super) fn bounded_offers<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<OpenDeal>, D::Error> {
    bounded::<D, _, MAX_ECONOMY_PLAYERS>(d)
}

impl DiplomacyView {
    pub fn truce_seconds(&self, player: PlayerId) -> u32 {
        self.seat(player).map_or(0, |seat| seat.truce_seconds)
    }

    pub(super) fn valid_deals(&self) -> bool {
        let mut others = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        self.offers.len() < MAX_ECONOMY_PLAYERS
            && self.offers.iter().all(|o| {
                o.from != o.to
                    && (o.from == self.viewer || o.to == self.viewer)
                    && others.insert(if o.from == self.viewer { o.to } else { o.from })
                    && o.id != 0
                    && ids.insert(o.id)
                    && (1..=aoe_core::DEAL_SECONDS).contains(&o.seconds_left)
                    && o.terms.valid()
            })
            && self.seats_listed.as_ref().is_none_or(|list| {
                list.seats.len() <= crate::MAX_ECONOMY_BUILDINGS
                    && list.seats.windows(2).all(|pair| pair[0].id < pair[1].id)
                    && list.seats.iter().all(|s| s.tile.checked().is_ok())
            })
    }
}
