//! One domain passes whole from one realm to another, for a deal between them
//! or a rule of conquest: its seat (a Town Center or a Castle), the buildings
//! and villagers that lie nearer to it than to any other seat of the realm, and
//! its seated officers. The old realm keeps its soldiers, even in shelter.
use super::*;
use crate::UnitKind;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileCoord, TileRect, WorldPosition};

/// Why a domain stayed where it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandoverError {
    /// The seat is no completed Town Center or Castle.
    NotASeat,
    /// The receiver already owns it, or is no player of this match who still
    /// rules.
    NoReceiver,
    /// The King must leave before the realm can give this seat away.
    Capital,
    /// The walk cannot be established because terrain could not be read.
    GroundUnavailable,
}

/// What passed with a domain.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DomainHandover {
    pub buildings: u32,
    /// Civilian workers and any officers who remained in their seat.
    pub people: u32,
}

fn centre(rect: TileRect) -> WorldPosition {
    WorldPosition::new(
        (rect.min.x + rect.max.x) * FIXED_SUBUNITS_PER_TILE / 2,
        (rect.min.y + rect.max.y) * FIXED_SUBUNITS_PER_TILE / 2,
    )
}

/// A read-only decision about one side of an exchange. No walking query
/// or other fallible operation remains once both plans are ready.
pub(super) struct Handover {
    from: PlayerId,
    to: PlayerId,
    buildings: Vec<EntityId>,
    units: Vec<EntityId>,
}

impl GameWorld {
    /// Hands the domain seated at `seat` from whoever owns it to `to`.
    /// Stockpiles and soldiers stay. A peaceful handover keeps the manager.
    /// A hostile capture kills him before the call.
    pub fn transfer_domain(
        &mut self,
        seat: EntityId,
        to: PlayerId,
        changed: &mut Vec<EntityId>,
    ) -> Result<DomainHandover, HandoverError> {
        let from = self
            .building(seat)
            .filter(|b| b.kind.is_domain_seat() && b.is_complete())
            .map(|b| b.player)
            .ok_or(HandoverError::NotASeat)?;
        let plan = self.plan_handover(from, to, &[seat])?;
        Ok(self.commit_handover(plan, changed))
    }

    /// How many workers live in each of this realm's domains, as a handover
    /// would count them. `None` while the ground cannot be read.
    pub(super) fn domain_people(&self, player: PlayerId) -> Option<BTreeMap<EntityId, u32>> {
        let seats: Vec<_> = self
            .player_buildings(player)
            .filter(|b| b.kind.is_domain_seat() && b.is_complete())
            .map(|b| (b.id, b.footprint))
            .collect();
        let workers = self.domain_workers(player);
        let owners = self.domain_owners(player, &seats, workers.iter().map(|&(_, t)| t))?;
        let mut people = BTreeMap::new();
        for owner in workers.iter().filter_map(|(_, tile)| owners.get(tile)) {
            *people.entry(*owner).or_default() += 1;
        }
        Some(people)
    }

    /// The villagers and fishing boats that go with the domain they stand in.
    fn domain_workers(&self, player: PlayerId) -> Vec<(EntityId, TileCoord)> {
        self.units
            .matching(player, |u| {
                u.hp > 0 && matches!(u.kind, UnitKind::Villager | UnitKind::FishingShip)
            })
            .into_iter()
            .map(|i| self.units[i].state)
            .filter(|u| !self.embarked(u.id))
            .map(|u| (u.id, u.position.tile_floor()))
            .collect()
    }

    /// The caller has checked that the sorted seats belong to this realm.
    pub(super) fn plan_handover(
        &self,
        from: PlayerId,
        to: PlayerId,
        selected: &[EntityId],
    ) -> Result<Handover, HandoverError> {
        if from == to || !self.economy.players.contains_key(&to) || self.defeated(to) {
            return Err(HandoverError::NoReceiver);
        }
        let capital = self.king(from).and_then(|(_, site)| site);
        if capital.is_some_and(|id| selected.binary_search(&id).is_ok()) {
            return Err(HandoverError::Capital);
        }

        let mut seats = Vec::new();
        let mut sites = Vec::new();
        for b in self.player_buildings(from) {
            if b.kind.is_domain_seat() && b.is_complete() {
                seats.push((b.id, b.footprint));
            } else if Some(b.id) != capital {
                sites.push((b.id, centre(b.footprint).tile_floor()));
            }
        }
        let workers = self.domain_workers(from);
        let targets = sites.iter().chain(&workers).map(|&(_, tile)| tile);
        let owners = self
            .domain_owners(from, &seats, targets)
            .ok_or(HandoverError::GroundUnavailable)?;
        let inside = |(id, tile)| {
            owners
                .get(&tile)
                .is_some_and(|owner| selected.binary_search(owner).is_ok())
                .then_some(id)
        };
        let mut buildings: Vec<_> = sites.into_iter().filter_map(inside).collect();
        buildings.extend_from_slice(selected);
        buildings.sort_unstable();
        let units: Vec<_> = workers.into_iter().filter_map(inside).collect();
        Ok(Handover {
            from,
            to,
            buildings,
            units,
        })
    }

    pub(super) fn commit_handover(
        &mut self,
        plan: Handover,
        changed: &mut Vec<EntityId>,
    ) -> DomainHandover {
        let Handover {
            from,
            to,
            buildings,
            units,
        } = plan;
        for &id in &buildings {
            self.evacuate_domain_guard(id, changed);
        }

        let mut people = self.transfer_units(from, to, &units, changed);
        for id in &buildings {
            if let Some(site) = self.economy.buildings.get(id) {
                for occupant in &site.garrison {
                    if occupant.unit.player == from && !occupant.unit.kind.is_councillor() {
                        changed.push(occupant.unit.id);
                        people += 1;
                    }
                }
            }
        }
        self.transfer_buildings(from, to, &buildings);
        if let Some(giver) = self.economy.players.get_mut(&from) {
            giver.population_used = giver.population_used.saturating_sub(people);
        }
        if let Some(receiver) = self.economy.players.get_mut(&to) {
            receiver.population_used = receiver.population_used.saturating_add(people);
        }
        self.refresh_population_cap(from);
        self.refresh_population_cap(to);
        DomainHandover {
            buildings: buildings.len() as u32,
            people,
        }
    }
}
