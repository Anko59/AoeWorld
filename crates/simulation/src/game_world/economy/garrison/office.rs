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
use crate::game_world::{IdMap, parallel};
use aoe_core::{ChunkCoord, SPATIAL_CHUNK_TILES, TileCoord};
use std::collections::{BTreeMap, BTreeSet};

mod retreat;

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
    pub(crate) healing: Vec<(EntityId, EntityId, u64)>,
    refused: Vec<(EntityId, EntityId, i32, i32)>,
}

impl GameWorld {
    pub(crate) fn shelter_records(&self) -> ShelterRecords {
        ShelterRecords {
            bells: self.economy.town_bells.iter().copied().collect(),
            healing: self
                .economy
                .occupied_garrisons
                .iter()
                .filter_map(|id| self.economy.buildings.get(id))
                .flat_map(|b| b.garrison.iter().map(|g| (b.id, g.unit.id, g.heal_at)))
                .collect(),
            danger: self.economy.safety.danger_records(),
            calm: self.economy.safety.calm_records(),
            refused: self
                .economy
                .safety
                .refused
                .iter()
                .map(|(&(id, shelter), &(x, y))| (id, shelter, x, y))
                .collect(),
        }
    }

    pub(crate) fn restore_shelters(&mut self, saved: &ShelterRecords) {
        // The freshly filled shelters are awake. Their first timer pass
        // must schedule the saved deadline, even for an unhurt King.
        for &(site, unit, due) in &saved.healing {
            if let Some(b) = self.building_mut(site)
                && let Ok(i) = b.garrison.binary_search_by_key(&unit, |g| g.unit.id)
            {
                b.garrison[i].heal_at = due;
            }
        }
        self.restore_town_bells(&saved.bells);
        self.economy.safety.restore(&saved.danger, &saved.calm);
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

/// Union of one player's office domains, in whole chunks. In each
/// column start after the last row already covered, even when a short
/// run lies entirely inside the preceding one.
fn domain_chunks(seats: &[Seat]) -> impl Iterator<Item = ChunkCoord> {
    let r = crate::STEWARD_RULES.radius_tiles;
    let size = SPATIAL_CHUNK_TILES;
    let mut runs = Vec::new();
    for seat in seats {
        let first = (seat.at.y - r).max(0).div_euclid(size);
        let last = (seat.at.y + r).div_euclid(size);
        for x in (seat.at.x - r).max(0).div_euclid(size)..=(seat.at.x + r).div_euclid(size) {
            runs.push((x, first, last));
        }
    }
    runs.sort_unstable();
    let mut covered = None;
    runs.into_iter().flat_map(move |(x, mut first, last)| {
        if let Some((column, through)) = covered
            && column == x
        {
            first = first.max(through + 1);
        }
        covered = Some((x, last.max(first - 1)));
        (first..=last).map(move |y| ChunkCoord { x, y })
    })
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

    /// Both indexes give office IDs in order. Within each player the
    /// Stewards still go first, then the Vassals, as in the sortie pass.
    fn office_seats(&self) -> Vec<(PlayerId, Vec<Seat>)> {
        let mut realms = BTreeMap::<PlayerId, Vec<Seat>>::new();
        for (&player, towns) in &self.economy.stewards.by_player {
            if !self.safety_turn(player) {
                continue;
            }
            for id in towns.keys() {
                let Some(town) = self
                    .economy
                    .steward_homes
                    .get(id)
                    .and_then(|home| home.town_center)
                    .and_then(|c| self.economy.buildings.get(&c))
                    .filter(|b| b.hp > 0 && b.is_complete())
                else {
                    continue;
                };
                realms.entry(player).or_default().push(Seat {
                    player,
                    at: footprint_center(town.footprint),
                    shelter: town.id,
                });
            }
        }
        for seat in self.vassal_seats(|player| self.safety_turn(player)) {
            if self
                .economy
                .buildings
                .get(&seat.shelter)
                .is_some_and(|b| b.hp > 0 && b.is_complete())
            {
                realms.entry(seat.player).or_default().push(seat);
            }
        }
        realms.into_iter().collect()
    }

    /// Every realm's danger is read once a second, a share of the realms on
    /// each tick.
    pub(super) fn safety_turn(&self, player: PlayerId) -> bool {
        let hz = u64::from(self.config.tick_hz).max(1);
        self.tick.0 % hz == u64::from(player.0) % hz
    }

    /// Workers held outside a full shelter have no movement left to report.
    /// When their ground is safe again, reopen hiring in the sleeping town.
    fn recall_after_danger(&mut self, player: PlayerId, previous: &BTreeSet<Cell>) {
        if self.vision.human_seats.is_empty() || self.vision.human_seats.contains(&player) {
            return;
        }
        let danger = self.economy.safety.danger.get(&player);
        let cleared = |at: &Cell| danger.is_none_or(|cells| !cells.contains(at));
        let per_chunk = SPATIAL_CHUNK_TILES / CELL_TILES;
        let chunks: BTreeSet<_> = previous
            .iter()
            .filter(|at| cleared(at))
            .map(|&(x, y)| (x.div_euclid(per_chunk), y.div_euclid(per_chunk)))
            .collect();
        let mut waiting = Vec::new();
        for (x, y) in chunks {
            let Some(ids) = self.chunks.get(&ChunkCoord { x, y }) else {
                continue;
            };
            for &id in ids {
                if self.lookup.bucket_owner(id) == player
                    && let Some(unit) = self.unit(id)
                    && self.is_stray_idle(&unit)
                {
                    let at = cell(unit.position.tile_floor());
                    if previous.contains(&at) && cleared(&at) {
                        waiting.push(unit);
                    }
                }
            }
        }
        for unit in waiting {
            self.recall_waiting_worker(&unit);
        }
    }

    /// The pass: read the danger, pull back the threatened, release the calm.
    pub(crate) fn advance_office_safety(&mut self) {
        let realms = self.office_seats();
        let world = &*self;
        let read = parallel::par_map_each(&realms, |(player, seats)| {
            domain_chunks(seats)
                .filter(|&chunk| world.enemies_present(&world.chunks.presence, chunk, *player))
                .filter(|&chunk| world.vision.sees_chunk(*player, chunk))
                .map(|chunk| (*player, chunk))
                .collect::<Vec<_>>()
        });
        // Chunk by chunk: one large realm keeps no worker waiting.
        let read = read.concat();
        let marked =
            parallel::par_map_each(&read, |&(player, chunk)| world.enemy_cells(player, chunk));
        let mut danger = std::mem::take(&mut self.economy.safety.danger);
        let previous: Vec<_> = danger
            .extract_if(.., |&player, _| self.safety_turn(player))
            .collect();
        for ((player, _), marked) in read.into_iter().zip(marked) {
            if marked.is_empty() {
                continue;
            }
            let cells = danger.entry(player).or_default();
            for (cx, cy) in marked {
                for dx in -REACH_CELLS..=REACH_CELLS {
                    for dy in -REACH_CELLS..=REACH_CELLS {
                        cells.insert((cx + dx, cy + dy));
                    }
                }
            }
        }
        self.economy.safety.danger = danger;
        for (player, cells) in previous {
            self.recall_after_danger(player, &cells);
        }
        if self.tick.0.is_multiple_of(u64::from(self.config.tick_hz)) {
            self.prune_refused();
        }
        self.end_sorties();
        if !self.economy.safety.danger.is_empty() {
            self.pull_threatened(&realms);
        }
        if !self.economy.occupied_garrisons.is_empty() {
            let seats: Vec<Seat> = realms.into_iter().flat_map(|(_, seats)| seats).collect();
            self.sortie(&seats);
            self.release_calm(&seats);
        }
    }

    /// The cells of `chunk` where `player` sees an armed enemy.
    fn enemy_cells(&self, player: PlayerId, chunk: ChunkCoord) -> BTreeSet<Cell> {
        let mut marked = BTreeSet::new();
        let ids = self.chunks.get(&chunk).map_or(&[][..], |ids| &ids[..]);
        // Few owners share a chunk: ask once for each run of them.
        let mut last = None;
        for id in ids {
            let owner = self.lookup.bucket_owner(*id);
            let hostile = match last {
                Some((known, hostile)) if known == owner => hostile,
                _ => self.is_enemy(player, owner),
            };
            last = Some((owner, hostile));
            if !hostile {
                continue;
            }
            let Some(&index) = self.lookup.get(id) else {
                continue;
            };
            let u = &self.units[index].state;
            let here = cell(u.position.tile_floor());
            if u.hp > 0
                && self.soldier_role(u.player, u.kind).is_some()
                && !marked.contains(&here)
                && self.unit_visible_to(player, *id)
            {
                marked.insert(here);
            }
        }
        marked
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
        // The clocks of the realms read on other ticks stay.
        let mut calm = std::mem::take(&mut self.economy.safety.calm_since);
        calm.retain(|shelter, _| {
            kept.contains(shelter)
                || self
                    .economy
                    .buildings
                    .get(shelter)
                    .is_some_and(|b| !self.safety_turn(b.player))
        });
        self.economy.safety.calm_since = calm;
    }
}

#[cfg(test)]
#[path = "../../tests/economy/steward/manager/domains.rs"]
mod tests;
