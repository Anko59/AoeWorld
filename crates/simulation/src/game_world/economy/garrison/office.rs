//! Offices keep their villagers out of a fight (#2283). Once a second the
//! offices' domains are read for armed enemies they can see, from the chunk
//! presence counts (no per-villager scan of enemies): the 8-tile cells within
//! reach of one are the player's danger cells. A villager an office put to
//! work (Steward worker, or builder hired by a Vassal's works) standing in a
//! danger cell is garrisoned in the nearest Town Center or castle with room,
//! or, with no room left, held in place; automatic orders do not start work in a danger cell;
//! and once no danger cell is near the shelter for a while, the garrisoned
//! villagers go back to what they were doing. Raiders that only stand near the
//! shelter would keep a town inside for good: they are fought (`sortie.rs`).
use super::*;
use crate::game_world::IdMap;
use aoe_core::{ChunkCoord, SPATIAL_CHUNK_TILES, TileCoord};
use std::collections::{BTreeMap, BTreeSet};

/// Side of a danger cell, in tiles.
const CELL_TILES: i32 = 8;
/// Cells around an armed enemy's own cell that are in its reach.
const REACH_CELLS: i32 = 2;
/// Cells around a shelter that must be free of danger before it lets go.
const CALM_CELLS: i32 = 3;
/// Seconds without danger near a shelter before its villagers go back.
const CALM_SECONDS: u64 = 10;

type Cell = (i32, i32);

fn cell(tile: TileCoord) -> Cell {
    (tile.x.div_euclid(CELL_TILES), tile.y.div_euclid(CELL_TILES))
}

/// Where danger is, rebuilt every pass, and the calm clocks; saved in the snapshot, not hashed.
#[derive(Debug, Default)]
pub(crate) struct Safety {
    danger: BTreeMap<PlayerId, BTreeSet<Cell>>,
    /// Since when each shelter with pulled-back villagers has had no danger near.
    calm_since: IdMap<u64>,
    /// The tile a villager stood on when its route to a shelter was refused.
    pub(crate) refused: BTreeMap<(EntityId, EntityId), (i32, i32)>,
    /// The villagers out on a sortie, and the work each left for its shelter.
    pub(crate) sorties: BTreeMap<EntityId, controls::ShelterIntent>,
}

/// The shelter state a save keeps: the rung town bells, where offices see
/// armed enemies and since when each shelter has been calm, so a restored
/// world decides what the running one would.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ShelterRecords {
    pub(crate) bells: Vec<EntityId>,
    danger: Vec<(PlayerId, Vec<Cell>)>,
    calm: Vec<(EntityId, u64)>,
    #[serde(default)]
    refused: Vec<(EntityId, EntityId, i32, i32)>,
    #[serde(default)]
    sorties: Vec<(EntityId, controls::ShelterIntent)>,
}

impl GameWorld {
    pub(crate) fn shelter_records(&self) -> ShelterRecords {
        ShelterRecords {
            bells: self.economy.town_bells.iter().copied().collect(),
            danger: self.economy.safety.danger_records(),
            calm: self.economy.safety.calm_records(),
            refused: self
                .economy
                .safety
                .refused
                .iter()
                .map(|(&(id, shelter), &(x, y))| (id, shelter, x, y))
                .collect(),
            sorties: self.economy.safety.sorties.clone().into_iter().collect(),
        }
    }

    pub(crate) fn restore_shelters(&mut self, saved: &ShelterRecords) {
        self.restore_town_bells(&saved.bells);
        self.economy.safety.restore(&saved.danger, &saved.calm);
        self.economy.safety.sorties = saved.sorties.iter().copied().collect();
        self.economy.safety.refused = saved
            .refused
            .iter()
            .map(|&(id, shelter, x, y)| ((id, shelter), (x, y)))
            .collect();
    }
}

impl Safety {
    pub(crate) fn danger_records(&self) -> Vec<(PlayerId, Vec<Cell>)> {
        self.danger
            .iter()
            .map(|(&player, cells)| (player, cells.iter().copied().collect()))
            .collect()
    }

    pub(crate) fn calm_records(&self) -> Vec<(EntityId, u64)> {
        self.calm_since
            .iter()
            .map(|(&id, &tick)| (id, tick))
            .collect()
    }

    pub(crate) fn restore(&mut self, danger: &[(PlayerId, Vec<Cell>)], calm: &[(EntityId, u64)]) {
        self.danger = danger
            .iter()
            .map(|(player, cells)| (*player, cells.iter().copied().collect()))
            .collect();
        self.calm_since = calm.iter().copied().collect();
    }
}

/// An office's seat: whose it is, where its domain is centred, and the Town
/// Center or castle its villagers shelter in.
#[derive(Clone, Copy)]
pub(crate) struct Seat {
    pub(crate) player: PlayerId,
    pub(crate) at: TileCoord,
    pub(crate) shelter: EntityId,
}

/// Whether a tile lies on or next to a building's footprint (its door ring).
fn beside(rect: TileRect, tile: TileCoord) -> bool {
    tile.x >= rect.min.x - 2
        && tile.x <= rect.max.x + 2
        && tile.y >= rect.min.y - 2
        && tile.y <= rect.max.y + 2
}

fn footprint_center(rect: TileRect) -> TileCoord {
    TileCoord::new(
        rect.min.x + rect.width() / 2,
        rect.min.y + rect.height() / 2,
    )
}

impl GameWorld {
    /// Whether an armed enemy one of `player`'s offices sees is near `tile`.
    /// Constant time, and nothing when no enemy is about.
    pub(crate) fn office_danger_at(&self, player: PlayerId, tile: TileCoord) -> bool {
        let danger = &self.economy.safety.danger;
        !danger.is_empty()
            && danger
                .get(&player)
                .is_some_and(|cells| cells.contains(&cell(tile)))
    }

    /// An automatic order (an office's, or a resumed job) is refused at
    /// `tile` while an armed enemy is near it; a player's own order is not.
    pub(crate) fn office_wary(&self, player: PlayerId, tile: TileCoord) -> bool {
        self.economy.stewards.automatic && self.office_danger_at(player, tile)
    }

    /// A villager an office put to work: a Steward's worker or a builder a
    /// Vassal's works hired.
    fn office_villager(&self, id: EntityId) -> bool {
        self.steward_controller(id).is_some()
            || self.economy.dispatch.hired.contains(&id)
            || self.economy.safety.sorties.contains_key(&id)
            // On its way to a shelter, a pulled-back builder has left both.
            || self.economy.shelter_intents.get(&id).is_some_and(|i| i.hired)
    }

    /// Counts a villager dying on an office's job (the benchmark counter).
    pub(crate) fn record_office_loss(&mut self, id: EntityId) {
        if self.office_villager(id) {
            self.route_metrics.office_villagers_lost += 1;
        }
    }

    fn office_seats(&self) -> Vec<Seat> {
        let mut seats = Vec::new();
        for id in &self.economy.stewards.active {
            let Some(home) = self.economy.steward_homes.get(id) else {
                continue;
            };
            let Some(town_center) = home
                .town_center
                .and_then(|c| self.economy.buildings.get(&c))
            else {
                continue;
            };
            seats.push(Seat {
                player: home.player,
                at: footprint_center(town_center.footprint),
                shelter: town_center.id,
            });
        }
        self.vassal_seats(&mut seats);
        seats.retain(|seat| {
            self.economy
                .buildings
                .get(&seat.shelter)
                .is_some_and(|b| b.hp > 0 && b.is_complete())
        });
        seats
    }

    /// The pass: read the danger, pull back the threatened, release the calm.
    pub(crate) fn advance_office_safety(&mut self) {
        if !self.tick.0.is_multiple_of(u64::from(self.config.tick_hz)) {
            return;
        }
        let seats = self.office_seats();
        let mut danger = BTreeMap::<PlayerId, BTreeSet<Cell>>::new();
        let mut scanned = BTreeSet::new();
        for seat in &seats {
            self.scan_domain(seat, &mut scanned, danger.entry(seat.player).or_default());
        }
        danger.retain(|_, cells| !cells.is_empty());
        self.economy.safety.danger = danger;
        self.prune_refused();
        self.end_sorties();
        if !self.economy.safety.danger.is_empty() {
            self.pull_threatened(&seats);
        }
        if !self.economy.occupied_garrisons.is_empty() {
            self.sortie(&seats);
            self.release_calm(&seats);
        }
    }

    /// Marks the danger cells of the armed enemies in the chunks of `seat`'s
    /// domain that hold an enemy at all.
    fn scan_domain(
        &self,
        seat: &Seat,
        scanned: &mut BTreeSet<(PlayerId, i32, i32)>,
        cells: &mut BTreeSet<Cell>,
    ) {
        let r = crate::STEWARD_RULES.radius_tiles;
        let size = SPATIAL_CHUNK_TILES;
        for y in (seat.at.y - r).max(0).div_euclid(size)..=(seat.at.y + r).div_euclid(size) {
            for x in (seat.at.x - r).max(0).div_euclid(size)..=(seat.at.x + r).div_euclid(size) {
                let chunk = ChunkCoord { x, y };
                if !self.enemies_present(&self.chunks.presence, chunk, seat.player)
                    || !scanned.insert((seat.player, x, y))
                {
                    continue;
                }
                let mut marked = BTreeSet::new();
                for id in self.chunks.get(&chunk).into_iter().flatten() {
                    let Some(&index) = self.lookup.get(id) else {
                        continue;
                    };
                    let u = &self.units[index].state;
                    let here = cell(u.position.tile_floor());
                    if u.hp > 0
                        && self.is_enemy(seat.player, u.player)
                        && super::super::general::role(u.kind).is_some()
                        && !marked.contains(&here)
                        && self.unit_visible_to(seat.player, *id)
                    {
                        marked.insert(here);
                    }
                }
                for (cx, cy) in marked {
                    for dx in -REACH_CELLS..=REACH_CELLS {
                        for dy in -REACH_CELLS..=REACH_CELLS {
                            cells.insert((cx + dx, cy + dy));
                        }
                    }
                }
            }
        }
    }

    fn pull_threatened(&mut self, seats: &[Seat]) {
        let players: Vec<_> = self.economy.safety.danger.keys().copied().collect();
        for player in players {
            let mut chunks = BTreeSet::new();
            for &(x, y) in &self.economy.safety.danger[&player] {
                let per_chunk = SPATIAL_CHUNK_TILES / CELL_TILES;
                chunks.insert((x.div_euclid(per_chunk), y.div_euclid(per_chunk)));
            }
            let mut threatened = Vec::new();
            for (x, y) in chunks {
                for id in self.chunks.get(&ChunkCoord { x, y }).into_iter().flatten() {
                    let Some(&index) = self.lookup.get(id) else {
                        continue;
                    };
                    let u = &self.units[index].state;
                    if u.player == player
                        && u.kind == UnitKind::Villager
                        && u.hp > 0
                        && self.office_danger_at(player, u.position.tile_floor())
                        && !self.economy.garrison_orders.contains_key(id)
                        && self.office_villager(*id)
                    {
                        threatened.push(*id);
                    }
                }
            }
            threatened.sort_unstable();
            self.keep_sorties(player, seats, &mut threatened);
            for id in threatened {
                self.pull_back(player, id, seats);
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
    fn pull_back(&mut self, player: PlayerId, id: EntityId, seats: &[Seat]) {
        let Some(at) = self.unit(id).map(|u| u.position.tile_floor()) else {
            return;
        };
        let here = (at.x, at.y);
        let mut shelters: Vec<_> = seats
            .iter()
            .filter(|seat| seat.player == player)
            .map(|seat| (distance_squared(at, seat.at), seat.shelter))
            .collect();
        shelters.sort_unstable();
        shelters.dedup_by_key(|&mut (_, shelter)| shelter);
        // A door the villager cannot walk to (a river, a wall) is not tried:
        // every try is a route order the router can only refuse.
        shelters.retain(|&(_, shelter)| self.door_reachable(id, at, shelter));
        let hired = self.economy.dispatch.hired.contains(&id);
        for &(_, shelter) in &shelters {
            if self.economy.safety.refused.get(&(id, shelter)) == Some(&here)
                || !self.shelter_has_room_for(id, shelter)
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

    /// Whether `shelter` has room for one more villager once the villagers
    /// already walking to its door (pulled back, not yet inside) are counted.
    fn shelter_has_room_for(&self, id: EntityId, shelter: EntityId) -> bool {
        let Some(building) = self.building(shelter) else {
            return false;
        };
        let footprint = building.footprint;
        let capacity = usize::from(self.building_garrison_capacity(&building));
        let reserved = usize::from(
            self.economy
                .garrison_reservations
                .get(&shelter)
                .copied()
                .unwrap_or(0),
        );
        let walkers = self
            .economy
            .shelter_intents
            .iter()
            .filter(|&(&other, intent)| {
                other != id
                    && intent.office
                    && !self.economy.garrison_orders.contains_key(&other)
                    && self.lookup.get(&other).is_some_and(|&index| {
                        self.units[index]
                            .order
                            .is_some_and(|order| beside(footprint, order.destination.tile_floor()))
                    })
            })
            .count();
        building.garrison.len() + reserved + walkers < capacity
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
    fn prune_refused(&mut self) {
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

    /// Lets the pulled-back villagers of a shelter go back to work once no
    /// danger has been near it for a while.
    fn release_calm(&mut self, seats: &[Seat]) {
        let now = self.tick.0;
        let hold = CALM_SECONDS * u64::from(self.config.tick_hz);
        let held: BTreeSet<_> = seats
            .iter()
            .map(|seat| (seat.shelter, seat.player, seat.at))
            .collect();
        let mut kept = BTreeSet::new();
        for (shelter, player, at) in held {
            if !self.economy.occupied_garrisons.contains(&shelter)
                || !self
                    .economy
                    .buildings
                    .get(&shelter)
                    .is_some_and(|b| b.garrison.iter().any(|g| g.intent.office))
            {
                continue;
            }
            kept.insert(shelter);
            let (cx, cy) = cell(at);
            let calm = self.economy.safety.danger.get(&player).is_none_or(|cells| {
                cells
                    .range((cx - CALM_CELLS, i32::MIN)..=(cx + CALM_CELLS, i32::MAX))
                    .all(|&(_, y)| (y - cy).abs() > CALM_CELLS)
            });
            if !calm {
                self.economy.safety.calm_since.remove(&shelter);
                continue;
            }
            let since = *self.economy.safety.calm_since.entry(shelter).or_insert(now);
            if now.saturating_sub(since) >= hold {
                let rehire: Vec<_> =
                    self.economy
                        .buildings
                        .get(&shelter)
                        .map_or_else(Vec::new, |b| {
                            b.garrison
                                .iter()
                                .filter(|g| g.intent.office && g.intent.hired)
                                .map(|g| g.unit.id)
                                .collect()
                        });
                self.release_matching(shelter, |occupant| occupant.intent.office, true);
                // Back on the works' job, the builder is the works' again.
                for id in rehire {
                    if self.economy.builders.contains_key(&id) {
                        self.economy.dispatch.hired.insert(id);
                    }
                }
                self.economy.safety.calm_since.remove(&shelter);
            }
        }
        self.economy
            .safety
            .calm_since
            .retain(|shelter, _| kept.contains(shelter));
    }
}
