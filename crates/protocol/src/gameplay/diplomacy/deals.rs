use super::*;
pub use aoe_core::{DealAction, DealClauses, DealOutcome, DealSeat, DealTerms, OpenDeal};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ListedSeats {
    pub player: PlayerId,
    #[serde(deserialize_with = "bounded_domains")]
    pub seats: Vec<DealSeat>,
}

fn bounded_domains<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DealSeat>, D::Error> {
    bounded::<D, _, { aoe_core::MAX_LISTED_SEATS }>(d)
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
                    && o.terms.give.valid_domain_count(o.domain_counts[0] as usize)
                    && o.terms.want.valid_domain_count(o.domain_counts[1] as usize)
            })
            && self
                .seats_listed
                .as_ref()
                .is_none_or(|list| DealSeat::valid_list(&list.seats))
    }
}
