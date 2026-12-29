use super::*;
use crate::GameUnit;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ferry {
    port: OfficeId,
    army: OfficeId,
    pub(super) holder: EntityId,
    from: TileCoord,
    to: TileCoord,
    passengers: Vec<EntityId>,
    sailing: bool,
    pub(super) retry_after: u64,
}

impl Ferry {
    fn matches(&self, intent: Intent) -> bool {
        intent.goal
            == Goal::Navy(NavyGoal::Ferry {
                army: self.army,
                from: self.from,
            })
            && intent.at == self.to
    }

    pub(super) fn valid(&self, world: &GameWorld, transport: EntityId) -> bool {
        let Some(ship) = world.unit(transport) else {
            return false;
        };
        ship.kind == UnitKind::TransportShip
            && ship.hp > 0
            && world.office(self.port).is_some_and(|office| {
                office.player == ship.player && office.id.rank == OfficeRank::Admiral
            })
            && world.office(self.army).is_some_and(|office| {
                office.player == ship.player && office.id.rank == OfficeRank::Captain
            })
            && self.from != self.to
            && world.transport_accepts_manifest(ship.player, self.passengers.len())
            && self
                .passengers
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                == self.passengers.len()
            && world
                .transport_cargo(transport)
                .iter()
                .all(|id| self.passengers.contains(id))
    }
}

impl GameWorld {
    pub(super) fn cancel_unboarded_ferries(&mut self, office: OfficeId, intent: Intent) {
        let cancelled: Vec<_> = self
            .economy
            .navy
            .ferries
            .iter()
            .filter_map(|(&ship, job)| {
                let affected = match office.rank {
                    OfficeRank::Admiral => job.port == office,
                    OfficeRank::Commodore => {
                        self.office(OfficeId::new(ship, OfficeRank::Skipper))
                            .and_then(|skipper| skipper.parent)
                            == Some(office)
                    }
                    OfficeRank::Skipper => office.anchor == ship,
                    _ => false,
                };
                (affected && !job.matches(intent) && self.transport_cargo(ship).is_empty())
                    .then_some(ship)
            })
            .collect();
        for ship in cancelled {
            self.release_navy_ferry(ship);
        }
    }

    pub(super) fn reserve_ferries(
        &mut self,
        port: OfficeId,
        army: OfficeId,
        from: TileCoord,
        to: TileCoord,
    ) {
        let Some(holder) = self.office(army).and_then(|office| office.holder) else {
            return;
        };
        if self.navy_ferry_holds(holder) {
            return;
        }
        let Some(roster) = self.economy.captains.armies.get(&holder) else {
            return;
        };
        let near_pickup = |id| {
            self.unit(id).is_some_and(|unit| {
                let tile = unit.position.tile_floor();
                let pickup_distance = distance_squared(tile, from);
                unit.hp > 0
                    && !self.embarked(id)
                    && in_navy_reach(pickup_distance)
                    && pickup_distance < distance_squared(tile, to)
            })
        };
        let passengers: Vec<_> = std::iter::once(holder)
            .chain(roster.members.iter().copied())
            .filter(|&id| near_pickup(id))
            .collect();
        if passengers.is_empty() {
            return;
        }
        let ships: BTreeSet<_> = self
            .economy
            .offices
            .children(port)
            .filter(|&group| {
                self.office(group).is_some_and(|group| {
                    group.holder.is_some() && group.direct_intent(self.tick.0).is_none()
                })
            })
            .flat_map(|group| self.economy.offices.children(group))
            .filter_map(|skipper| {
                let skipper = self.office(skipper)?;
                skipper
                    .direct_intent(self.tick.0)
                    .is_none()
                    .then_some(skipper.holder)
                    .flatten()
            })
            .filter(|&ship| {
                self.unit(ship)
                    .is_some_and(|unit| unit.kind == UnitKind::TransportShip && unit.hp > 0)
                    && self.transport_cargo(ship).is_empty()
                    && !self.economy.navy.ferries.contains_key(&ship)
            })
            .collect();
        if ships.is_empty() {
            return;
        }
        self.economy.navy.held_armies.insert(holder);
        let mut passengers = passengers.into_iter();
        for ship in ships {
            let passengers: Vec<_> = passengers
                .by_ref()
                .take(self.transport_open_seats(ship))
                .collect();
            if passengers.is_empty() {
                break;
            }
            self.economy.navy.ferries.insert(
                ship,
                Ferry {
                    port,
                    army,
                    holder,
                    from,
                    to,
                    passengers,
                    sailing: false,
                    retry_after: 0,
                },
            );
        }
    }

    pub(crate) fn navy_ferry_holds(&self, captain: EntityId) -> bool {
        self.economy.navy.held_armies.contains(&captain)
            || self
                .economy
                .transport_journeys
                .values()
                .any(|j| j.passengers.contains(&captain))
    }

    pub(in crate::game_world::navy) fn navy_ferry_boards(
        &self,
        ship: EntityId,
        id: EntityId,
    ) -> bool {
        self.economy
            .navy
            .ferries
            .get(&ship)
            .is_some_and(|job| job.passengers.contains(&id))
    }

    pub(super) fn release_navy_ferry(&mut self, ship: EntityId) {
        if let Some(job) = self.economy.navy.ferries.remove(&ship) {
            self.cancel_transport_journey(ship);
            if !self
                .economy
                .navy
                .ferries
                .values()
                .any(|other| other.holder == job.holder)
            {
                self.economy.navy.held_armies.remove(&job.holder);
            }
        }
    }

    pub(super) fn ferry_escort_contact(&self, army: OfficeId, ship: GameUnit) -> Option<TileCoord> {
        let at = ship.position.tile_floor();
        self.economy
            .navy
            .ferries
            .iter()
            .filter(|(_, job)| job.army == army)
            .filter_map(|(&transport, _)| self.unit(transport))
            .map(|carrier| {
                (
                    distance_squared(at, carrier.position.tile_floor()),
                    carrier.id,
                    carrier.position.tile_floor(),
                )
            })
            .min()
            .filter(|(distance, _, _)| *distance > 16)
            .map(|(_, _, goal)| goal)
    }

    pub(super) fn run_navy_ferry(
        &mut self,
        ship: EntityId,
        intent: Option<Intent>,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(job) = self
            .economy
            .navy
            .ferries
            .get(&ship)
            .filter(|job| self.tick.0 >= job.retry_after)
        else {
            return;
        };
        let cargo = self.transport_cargo(ship);
        if !intent.is_some_and(|intent| job.matches(intent)) && !job.sailing && cargo.is_empty() {
            let held_by_command = self
                .economy
                .offices
                .held_by(OfficeRank::Skipper, ship)
                .and_then(|id| self.office(id))
                .is_some_and(|skipper| {
                    skipper.direct_intent(self.tick.0).is_some()
                        || skipper
                            .parent
                            .and_then(|id| self.office(id))
                            .is_none_or(|group| {
                                group.holder.is_none() || group.direct_intent(self.tick.0).is_some()
                            })
                });
            if self
                .office(job.port)
                .and_then(|office| office.intent(self.tick.0))
                .is_none_or(|intent| !job.matches(intent))
                || held_by_command
            {
                self.release_navy_ferry(ship);
            }
            // The Admiral can reserve the trip before the Commodore's next visit.
            return;
        }
        if self.economy.transport_journeys.contains_key(&ship) {
            return;
        }
        if job.sailing && cargo.is_empty() {
            let landed = job
                .passengers
                .iter()
                .filter(|&&id| {
                    self.unit(id).is_some_and(|unit| {
                        unit.hp > 0
                            && !self.embarked(id)
                            && distance_squared(unit.position.tile_floor(), job.to) <= 4
                    })
                })
                .count();
            self.economy.navy.landed += landed as u64;
            self.release_navy_ferry(ship);
            return;
        }
        let Some(unit) = self.unit(ship) else { return };
        if unit.moving || unit.planning {
            return;
        }
        let cargo = cargo.to_vec();
        let waiting: Vec<_> = job
            .passengers
            .iter()
            .copied()
            .filter(|id| {
                !cargo.contains(id)
                    && self.unit(*id).is_some_and(|passenger| {
                        passenger.hp > 0 && passenger.player == unit.player
                    })
                    && !self.embarked(*id)
            })
            .collect();
        if !job.sailing && !waiting.is_empty() {
            if self.issue_load(unit.player, &waiting, ship).is_err() {
                self.release_navy_ferry(ship);
            } else {
                changed.extend(waiting);
                changed.push(ship);
            }
        } else if cargo.is_empty() {
            self.release_navy_ferry(ship);
        } else if self.issue_unload(unit.player, ship, job.to).is_ok() {
            if let Some(job) = self.economy.navy.ferries.get_mut(&ship) {
                job.sailing = true;
            }
            changed.extend(cargo);
            changed.push(ship);
        } else if let Some(job) = self.economy.navy.ferries.get_mut(&ship) {
            job.retry_after = self.tick.0 + u64::from(self.config.tick_hz);
        }
    }
}
