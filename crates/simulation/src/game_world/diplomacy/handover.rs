//! One domain passes whole from one realm to another, for a deal between them
//! or a rule of conquest: its seat (a Town Center or a Castle), the buildings
//! and villagers that lie nearer to it than to any other seat of the realm, and
//! whoever is inside. Soldiers in the field stay with the old realm.
use super::*;
use crate::{BuildingKind, UnitKind};
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileRect, WorldPosition};

/// Why a domain stayed where it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandoverError {
    /// The seat is no completed Town Center or Castle.
    NotASeat,
    /// The receiver already owns it, or is no player of this match who still
    /// rules.
    NoReceiver,
}

/// What passed with a domain.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DomainHandover {
    pub buildings: u32,
    /// Villagers and boats outside, and everyone sheltered in the buildings.
    pub people: u32,
}

const fn is_seat(kind: BuildingKind) -> bool {
    matches!(kind, BuildingKind::TownCenter | BuildingKind::Castle)
}

fn centre(rect: TileRect) -> WorldPosition {
    WorldPosition::new(
        (rect.min.x + rect.max.x) * FIXED_SUBUNITS_PER_TILE / 2,
        (rect.min.y + rect.max.y) * FIXED_SUBUNITS_PER_TILE / 2,
    )
}

fn square(a: WorldPosition, b: WorldPosition) -> i64 {
    let (x, y) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    x * x + y * y
}

impl GameWorld {
    /// Hands the domain seated at `seat` from whoever owns it to `to`.
    /// Stockpiles stay. Whoever is inside a passing building goes along: a
    /// rule that kills a manager with his seat does so before the call.
    pub fn transfer_domain(
        &mut self,
        seat: EntityId,
        to: PlayerId,
        changed: &mut Vec<EntityId>,
    ) -> Result<DomainHandover, HandoverError> {
        let (from, home) = self
            .building(seat)
            .filter(|b| is_seat(b.kind) && b.is_complete())
            .map(|b| (b.player, centre(b.footprint)))
            .ok_or(HandoverError::NotASeat)?;
        if from == to
            || !self.economy.players.contains_key(&to)
            || self.surrendered_to(to).is_some()
        {
            return Err(HandoverError::NoReceiver);
        }
        let others: Vec<_> = self
            .player_buildings(from)
            .filter(|b| b.id != seat && is_seat(b.kind) && b.is_complete())
            .map(|b| centre(b.footprint))
            .collect();
        let inside = |at: WorldPosition| {
            let near = square(at, home);
            others.iter().all(|&other| near <= square(at, other))
        };
        let buildings: Vec<_> = self
            .player_buildings(from)
            .filter(|b| {
                b.id == seat || !(is_seat(b.kind) && b.is_complete()) && inside(centre(b.footprint))
            })
            .map(|b| b.id)
            .collect();
        let units: Vec<_> = self
            .units
            .matching(from, |unit| {
                unit.hp > 0
                    && matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
                    && inside(unit.position)
            })
            .into_iter()
            .map(|at| self.units[at].state.id)
            .collect();

        // A Steward and a Governor are known by where they sit: they leave
        // that seat of the old realm and take it again in the new one.
        let mut seated = Vec::new();
        for &id in &buildings {
            let Some(building) = self.building(id) else {
                continue;
            };
            let own = building.garrison.iter().filter(|g| g.unit.player == from);
            seated.extend(own.map(|g| (id, g.unit.id, g.unit.kind)));
        }
        for &(_, id, kind) in &seated {
            match kind {
                UnitKind::Steward => self.forget_steward(id),
                UnitKind::Governor => self.unseat_governor(id),
                _ => {}
            }
        }

        let mut people = self.transfer_units(from, to, &units, changed);
        self.transfer_buildings(from, to, &buildings);
        people += seated.len() as u32;

        for &(building, id, kind) in &seated {
            match kind {
                UnitKind::Steward => {
                    let Some(at) = self.building(building).map(|b| centre(b.footprint)) else {
                        continue;
                    };
                    self.register_steward(id, to, at);
                    self.set_steward_town_center(id, Some(building));
                }
                UnitKind::Governor => self.seat_governor(id, building),
                _ => {}
            }
            changed.push(id);
        }

        if let Some(giver) = self.economy.players.get_mut(&from) {
            giver.population_used = giver.population_used.saturating_sub(people);
        }
        if let Some(receiver) = self.economy.players.get_mut(&to) {
            receiver.population_used = receiver.population_used.saturating_add(people);
        }
        self.refresh_population_cap(from);
        self.refresh_population_cap(to);
        Ok(DomainHandover {
            buildings: buildings.len() as u32,
            people,
        })
    }
}
