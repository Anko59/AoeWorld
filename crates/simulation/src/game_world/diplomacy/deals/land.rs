use super::*;
use crate::{GameBuilding, UnitKind};

/// Every domain promised by a side, even those implicit in a province.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Estate {
    pub(super) seats: Vec<EntityId>,
    provinces: BTreeMap<EntityId, u64>,
}

impl Estate {
    pub(super) fn valid(&self, terms: &DealClauses) -> bool {
        self.seats.windows(2).all(|p| p[0] < p[1])
            && terms
                .domains
                .iter()
                .all(|id| self.seats.binary_search(id).is_ok())
            && self.provinces.len() == terms.provinces.len()
            && terms
                .provinces
                .iter()
                .all(|id| self.provinces.contains_key(id))
            && terms.valid_domain_count(self.seats.len())
    }
}

#[derive(Clone, Copy)]
pub(super) enum Access<'a> {
    Owner,
    Request(Option<&'a Proposal>),
}

impl GameWorld {
    fn towns(&self, player: PlayerId) -> impl Iterator<Item = std::borrow::Cow<'_, GameBuilding>> {
        [BuildingKind::TownCenter, BuildingKind::Castle]
            .into_iter()
            .flat_map(move |kind| self.player_buildings_of(player, kind))
            .filter(|b| b.is_complete() && b.hp > 0)
    }

    /// The last list requested by a player. A private observation, never used
    /// as authority for the offer or replayed as a source of ownership.
    pub fn listed_seats(&self, player: PlayerId) -> Option<(PlayerId, &[DealSeat])> {
        self.diplomacy
            .listings
            .get(&player)
            .map(|(_, owner, list)| (*owner, list.as_slice()))
    }

    pub(super) fn list_seats(
        &mut self,
        player: PlayerId,
        owner: PlayerId,
    ) -> Result<(), EconomyError> {
        if self.defeated(player)
            || !self.economy.players.contains_key(&player)
            || !self.economy.players.contains_key(&owner)
            || self
                .diplomacy
                .listings
                .get(&player)
                .is_some_and(|(tick, ..)| *tick == self.tick.0)
        {
            return Err(EconomyError::InvalidDiplomaticSeat);
        }
        self.require_meeting(player, owner)?;
        // Only its owner is told which seat holds the King.
        let capital = self
            .king(owner)
            .and_then(|(_, site)| site)
            .filter(|_| owner == player);
        // Land an open offer names is already disclosed to the other side.
        let offered = self
            .diplomacy
            .peace
            .deals
            .pairs
            .get(&seat_pair(owner, player))
            .and_then(|state| state.pending.as_ref())
            .map(|p| &p.land[usize::from(p.from != owner)].seats);
        let home = self
            .king(player)
            .and_then(|(_, site)| self.building(site?))
            .map(|b| b.footprint.min);
        let people = (owner == player)
            .then(|| self.domain_people(owner))
            .flatten();
        let mut list = Vec::new();
        let mut governors = BTreeMap::new();
        let mut unavailable = BTreeSet::new();
        for town in self.towns(owner) {
            let tile = town.footprint.min;
            let province = self.economy.provinces.at(tile);
            if Some(town.id) == capital
                || owner != player
                    && !offered.is_some_and(|ids| ids.binary_search(&town.id).is_ok())
                    && !self.building_visible_to(player, town.footprint)
            {
                unavailable.extend(province);
                continue;
            }
            if let Some(province) = province
                && let Some(id) = self.province_governor(owner, province)
                && town.garrison.iter().any(|g| g.unit.id == id)
            {
                governors.insert(province, id);
            }
            list.push(DealSeat {
                id: town.id,
                tile,
                governor: None,
                from_capital: home.map(|home| {
                    let (x, y) = (tile.x.abs_diff(home.x), tile.y.abs_diff(home.y));
                    (u64::from(x).pow(2) + u64::from(y).pow(2)).isqrt() as u32
                }),
                people: people
                    .as_ref()
                    .map(|p| p.get(&town.id).copied().unwrap_or_default()),
            });
        }
        for province in unavailable {
            governors.remove(&province);
        }
        for seat in &mut list {
            seat.governor = self
                .economy
                .provinces
                .at(seat.tile)
                .and_then(|p| governors.get(&p).copied());
        }
        list.sort_unstable_by_key(|s| s.id);
        if !DealSeat::valid_list(&list) {
            return Err(EconomyError::InvalidTarget);
        }
        self.diplomacy
            .listings
            .insert(player, (self.tick.0, owner, list));
        Ok(())
    }

    /// Only one's own land, a seat in sight, or a reference already disclosed
    /// in an incoming offer may be named. Never consult a foreign stockpile.
    pub(super) fn estate(
        &self,
        owner: PlayerId,
        receiver: PlayerId,
        side: &DealClauses,
        access: Access<'_>,
    ) -> Result<Estate, EconomyError> {
        let invalid = EconomyError::InvalidTarget;
        if side.domains.is_empty() && side.provinces.is_empty() {
            return Ok(Estate::default());
        }
        let mut estate = Estate::default();
        let mut seats = BTreeSet::new();
        let capital = self.king(owner).and_then(|(_, site)| site);
        let known = |b: &GameBuilding, governor: Option<EntityId>| {
            let Access::Request(previous) = access else {
                return true;
            };
            self.building_visible_to(receiver, b.footprint)
                || previous.is_some_and(|p| match governor {
                    Some(id) => {
                        p.terms.give.provinces.contains(&id)
                            && p.land[0].seats.binary_search(&b.id).is_ok()
                    }
                    None => p.terms.give.domains.contains(&b.id),
                })
        };
        if !side.provinces.is_empty() {
            // The Governor must still hold the office, in his own realm.
            for town in self.towns(owner) {
                let Some(province) = self.economy.provinces.at(town.footprint.min) else {
                    continue;
                };
                let Some(id) = self.province_governor(owner, province) else {
                    continue;
                };
                if side.provinces.contains(&id)
                    && town.garrison.iter().any(|g| g.unit.id == id)
                    && known(&town, Some(id))
                {
                    estate.provinces.insert(id, province);
                }
            }
            if estate.provinces.len() != side.provinces.len() {
                return Err(invalid);
            }
            for town in self.towns(owner) {
                if let Some(province) = self.economy.provinces.at(town.footprint.min)
                    && let Some((&governor, _)) =
                        estate.provinces.iter().find(|&(_, &p)| p == province)
                {
                    // A count of all domains would otherwise reveal hidden towns.
                    if !known(&town, Some(governor)) {
                        return Err(invalid);
                    }
                    seats.insert(town.id);
                }
            }
        }
        for &id in &side.domains {
            let Some(b) = self.building(id) else {
                return Err(invalid);
            };
            if b.player != owner
                || !b.kind.is_domain_seat()
                || !b.is_complete()
                || b.hp == 0
                || !known(&b, None)
                || !seats.insert(id)
            {
                return Err(invalid);
            }
        }
        // Refusing a request for it would tell the asker where the King sits:
        // only the owner's side is checked, at signing at the latest.
        if matches!(access, Access::Owner) && capital.is_some_and(|id| seats.contains(&id)) {
            return Err(invalid);
        }
        for &id in &seats {
            let b = self.building(id).ok_or(EconomyError::InvalidTarget)?;
            if b.garrison.iter().any(|g| g.unit.kind == UnitKind::Governor)
                && let Some(province) = self.economy.provinces.at(b.footprint.min)
                && self.province_claimed(receiver, province, None)
            {
                return Err(EconomyError::GovernorExists);
            }
        }
        estate.seats = seats.into_iter().collect();
        Ok(estate)
    }
}
