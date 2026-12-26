//! The card of a seated Governor as its garrison entry carries it to the wire.
use super::*;

/// What the owner sees of a seated Governor, kept on its garrison entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GovernorStatus {
    pub province: u64,
    pub stewards: u8,
    pub vassals: u8,
    pub held_by_king: bool,
    pub intent: Option<(GovernorGoal, TileCoord)>,
    pub capacity: u8,
    pub towns: [Option<EntityId>; GOVERNOR_TOWNS],
    pub castle: Option<EntityId>,
    pub income: [u32; 4],
    pub stops: GovernorStops,
}

impl GameWorld {
    /// The seat's card: staffing against the design capacity, and the intent.
    pub fn governor_card(&self, unit: EntityId) -> Option<GovernorCard> {
        let office = self.office_held_by(OfficeRank::Governor, unit)?;
        let province = office.territory.province?;
        let sites = self.province_sites(office.player, province);
        let now = self.tick.0;
        let mut towns: Vec<_> = sites
            .towns
            .iter()
            .map(|t| (distance(t.at, office.territory.seat), t.id))
            .collect();
        towns.sort_unstable();
        let mut named = [None; GOVERNOR_TOWNS];
        for (slot, (_, id)) in named.iter_mut().zip(towns) {
            *slot = Some(id);
        }
        let district = economy::District::Province(province);
        let income = self
            .economy
            .office_income
            .districts_recent(
                OfficeId::steward(office.player, district),
                now,
                self.config.tick_hz,
            )
            .map(|v| u32::try_from(v).unwrap_or(u32::MAX));
        let capacity = self
            .economy
            .provinces
            .settlement(province)
            .map_or(0, |land| expansion::capacity(land.area, land.resources));
        Some(GovernorCard {
            capacity: u8::try_from(capacity).unwrap_or(u8::MAX),
            towns: named,
            castle: sites
                .castles
                .iter()
                .filter(|c| c.reserved || c.available)
                .min_by_key(|c| (!c.reserved, c.id))
                .map(|c| c.id),
            income,
            holder: office.holder,
            province,
            building: self.building_at(office.territory.seat),
            stewards: u8::try_from(sites.towns.iter().filter(|t| t.steward.is_some()).count())
                .unwrap_or(u8::MAX),
            vassals: sites.vassals,
            intent: office.intent(now),
            held_by_king: office.direct_intent(now).is_some(),
            report: office.last_report.clone(),
            stops: self.economy.offices.governor_stops(office.id),
        })
    }

    /// Writes the Governor's card onto its garrison entry for the wire.
    pub(in crate::game_world) fn refresh_governor_status(&mut self, unit: EntityId) {
        let Some(card) = self.governor_card(unit) else {
            return;
        };
        let status = GovernorStatus {
            province: card.province,
            stewards: card.stewards,
            vassals: card.vassals,
            held_by_king: card.held_by_king,
            capacity: card.capacity,
            towns: card.towns,
            castle: card.castle,
            income: card.income,
            stops: card.stops,
            intent: card.intent.and_then(|intent| match intent.goal {
                Goal::Governor(goal) => Some((goal, intent.at)),
                _ => None,
            }),
        };
        let Some(building) = card.building else {
            return;
        };
        if let Some(entry) = self
            .building_mut(building)
            .and_then(|b| b.garrison.iter_mut().find(|g| g.unit.id == unit))
        {
            entry.governor = Some(status);
        }
    }

    pub(super) fn set_steward_weights(
        &mut self,
        player: PlayerId,
        steward: EntityId,
        weights: [u8; 4],
    ) {
        if let Some(settings) = self.steward_settings(steward) {
            let _ = self.issue_steward_settings(
                player,
                steward,
                StewardSettings {
                    weights,
                    ..settings
                },
            );
        }
    }
}

pub(super) fn distance(a: TileCoord, b: TileCoord) -> i32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}
