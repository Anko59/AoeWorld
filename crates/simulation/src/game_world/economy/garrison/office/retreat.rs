//! Threatened villagers walk to the nearest shelter with room, or hold still.
use super::*;

impl GameWorld {
    /// Sends the threatened villagers of the realms that own `seats` to shelter.
    pub(super) fn pull_threatened(&mut self, seats: &[Seat]) {
        // Who walks to a shelter without a place reserved there: read once, as
        // `issue_garrison` reserves one for everybody sent from here.
        let walking: Vec<_> = self
            .economy
            .shelter_intents
            .iter()
            .filter(|&(&id, intent)| {
                intent.office && !self.economy.garrison_orders.contains_key(&id)
            })
            .map(|(&id, _)| id)
            .collect();
        // Only the realms whose seats were read this tick.
        let read: BTreeSet<_> = seats.iter().map(|seat| seat.player).collect();
        let players: Vec<_> = self
            .economy
            .safety
            .danger
            .keys()
            .copied()
            .filter(|player| read.contains(player))
            .collect();
        for player in players {
            let mut chunks = BTreeSet::new();
            for &(x, y) in &self.economy.safety.danger[&player] {
                let per_chunk = SPATIAL_CHUNK_TILES / CELL_TILES;
                chunks.insert((x.div_euclid(per_chunk), y.div_euclid(per_chunk)));
            }
            let chunks: Vec<_> = chunks.into_iter().collect();
            let world = &*self;
            let mut threatened = parallel::par_map_each(&chunks, |&(x, y)| {
                let near = world
                    .chunks
                    .get(&ChunkCoord { x, y })
                    .map_or(&[][..], |ids| &ids[..]);
                let own = near
                    .iter()
                    .filter(|id| world.lookup.bucket_owner(**id) == player);
                own.copied()
                    .filter(|id| {
                        world.lookup.get(id).is_some_and(|&index| {
                            let u = &world.units[index].state;
                            u.player == player
                                && u.kind == UnitKind::Villager
                                && u.hp > 0
                                && world.office_danger_at(player, u.position.tile_floor())
                                && !world.economy.garrison_orders.contains_key(id)
                                && world.office_villager(*id)
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .concat();
            threatened.sort_unstable();
            self.keep_sorties(player, seats, &mut threatened);
            if threatened.is_empty() {
                continue;
            }
            // Nobody leaves a shelter during this pass: a full one stays full.
            let mut candidates: Vec<Seat> = seats
                .iter()
                .copied()
                .filter(|seat| seat.player == player && self.available_places(seat.shelter) != 0)
                .collect();
            for id in threatened {
                self.pull_back(player, id, &mut candidates, &walking);
            }
        }
    }

    /// Whether the region layer can connect `from` to a free tile beside
    /// `shelter`; what it cannot decide counts as reachable.
    fn door_reachable(&self, id: EntityId, from: TileCoord, shelter: EntityId) -> bool {
        let (Some(unit), Some(building)) = (self.unit(id), self.economy.buildings.get(&shelter))
        else {
            return false;
        };
        let Some(bucket) = aoe_map::LandBucket::for_radius(unit.kind.collision_radius()) else {
            return true;
        };
        let doors = perimeter(building.footprint)
            .into_iter()
            .filter(|tile| self.tile_passable(*tile));
        let mut any = false;
        for door in doors {
            any = true;
            match self.land_reachable_bounded(unit.player, bucket, from, door) {
                Ok(aoe_map::RegionReachability::Unreachable) => {}
                _ => return true,
            }
        }
        !any
    }

    /// Garrisons one villager in the nearest shelter with room (walkers to its
    /// door count against the room). A shelter whose route was refused from
    /// this tile is not asked again until the villager moves; with no shelter
    /// left, the villager holds where it stands and sends no order (#2283).
    fn pull_back(
        &mut self,
        player: PlayerId,
        id: EntityId,
        seats: &mut Vec<Seat>,
        walking: &[EntityId],
    ) {
        let Some(at) = self.unit(id).map(|u| u.position.tile_floor()) else {
            return;
        };
        let here = (at.x, at.y);
        let mut shelters: Vec<_> = seats
            .iter()
            .map(|seat| (distance_squared(at, seat.at), seat.shelter))
            .collect();
        shelters.sort_unstable();
        shelters.dedup_by_key(|&mut (_, shelter)| shelter);
        let hired = self.economy.dispatch.hired.contains(&id);
        for &(_, shelter) in &shelters {
            if self.economy.safety.refused.get(&(id, shelter)) == Some(&here)
                || !self.shelter_has_room_for(id, shelter, walking)
                // A door the villager cannot walk to (a river, a wall) is not
                // tried: every try is a route order the router can only
                // refuse. Asked nearest first, as each answer is a search.
                || !self.door_reachable(id, at, shelter)
            {
                continue;
            }
            match self.issue_garrison(player, id, shelter) {
                Ok(()) => {
                    let intent = self.economy.shelter_intents.entry(id).or_default();
                    intent.office = true;
                    intent.hired = hired;
                    // Back from a sortie, it still has the work it left before.
                    if let Some(left) = self.economy.safety.sorties.remove(&id) {
                        intent.work = left.work;
                        intent.hired |= left.hired;
                    }
                    if self.available_places(shelter) == 0 {
                        seats.retain(|seat| seat.shelter != shelter);
                    }
                    return;
                }
                Err(EconomyError::Movement(crate::GameWorldError::Unreachable)) => {
                    self.economy.safety.refused.insert((id, shelter), here);
                }
                Err(_) => {}
            }
        }
        self.hold_back(id);
    }

    /// Places neither taken nor reserved.
    fn available_places(&self, shelter: EntityId) -> usize {
        let Some(building) = self.economy.buildings.get(&shelter) else {
            return 0;
        };
        let capacity = usize::from(self.building_garrison_capacity(building));
        let reserved = usize::from(
            self.economy
                .garrison_reservations
                .get(&shelter)
                .copied()
                .unwrap_or(0),
        );
        capacity.saturating_sub(building.garrison.len() + reserved)
    }

    fn shelter_has_room_for(&self, id: EntityId, shelter: EntityId, walking: &[EntityId]) -> bool {
        if walking.is_empty() {
            return true;
        }
        let footprint = self.economy.buildings[&shelter].footprint;
        let walkers = walking
            .iter()
            .filter(|&&other| {
                other != id
                    && self
                        .economy
                        .shelter_intents
                        .get(&other)
                        .is_some_and(|intent| intent.office)
                    && !self.economy.garrison_orders.contains_key(&other)
                    && self.lookup.get(&other).is_some_and(|&index| {
                        self.units[index]
                            .order
                            .is_some_and(|order| beside(footprint, order.destination.tile_floor()))
                    })
            })
            .count();
        walkers < self.available_places(shelter)
    }

    /// The villager stops its work and stands still; it sends no order.
    fn hold_back(&mut self, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        self.stop_gathering(id);
        self.economy.builders.remove(&id);
        self.stop_movement(index);
        self.units[index].state.task = UnitTask::Idle;
    }

    /// Forgets a refused shelter route once its villager has moved, or the
    /// villager or the shelter is gone.
    pub(super) fn prune_refused(&mut self) {
        let stale: Vec<_> = self
            .economy
            .safety
            .refused
            .iter()
            .filter(|&(&(id, shelter), &(x, y))| {
                !self.economy.buildings.contains_key(&shelter)
                    || self.unit(id).is_none_or(|u| {
                        let tile = u.position.tile_floor();
                        (tile.x, tile.y) != (x, y)
                    })
            })
            .map(|(&key, _)| key)
            .collect();
        for key in stale {
            self.economy.safety.refused.remove(&key);
        }
    }
}
