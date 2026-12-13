use super::{BuildingKind, EconomyError, VILLAGE_RULES};
use crate::{GameWorld, GameWorldError, Terrain, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use std::collections::{BTreeSet, VecDeque};

mod conquest;
mod removal;

/// The outermost bulk load under way. Its end counts the owners it touched,
/// also when the load fails or unwinds: no later count is left waiting.
struct HousingBatch<'a>(&'a mut GameWorld);

impl Drop for HousingBatch<'_> {
    fn drop(&mut self) {
        for player in self.0.economy.housing_due.take().unwrap_or_default() {
            self.0.refresh_population_cap(player);
        }
    }
}

impl GameWorld {
    /// Player orders need tile-exact exploration of the entire footprint.
    /// Check knowledge before terrain/occupancy to avoid probing black ground.
    pub(super) fn validate_explored_footprint(
        &self,
        player: PlayerId,
        footprint: TileRect,
    ) -> Result<(), EconomyError> {
        if !footprint.valid(self.config.width_tiles, self.config.height_tiles) {
            return Err(EconomyError::InvalidFootprint);
        }
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                if self.visibility(player, TileCoord::new(x, y))
                    == crate::TileVisibility::Unexplored
                {
                    return Err(EconomyError::UnexploredFootprint);
                }
            }
        }
        Ok(())
    }

    pub fn tile_passable(&self, tile: TileCoord) -> bool {
        !self.economy.blocked_tiles.contains(&tile) && self.terrain.passable(tile, self.config)
    }

    pub(crate) fn tile_free(&self, tile: TileCoord) -> bool {
        self.tile_passable(tile)
            && !self.rect_has_unit(TileRect::new(tile, TileCoord::new(tile.x + 1, tile.y + 1)))
    }

    pub(crate) fn recovery_site_free(&self, tile: TileCoord) -> bool {
        self.tile_free(tile)
            && !self.living_animal_at(tile)
            && !self.destination_tile_reserved(tile)
            && !self.tile_reserved_by_building(tile)
    }

    /// `!query(rect).0.is_empty()`, stopping at the first unit: no ordered
    /// copy of every unit in the rect's chunks just to see if one is there
    /// (a one-tile check in a town read hundreds, #978).
    pub(crate) fn rect_has_unit(&self, rect: TileRect) -> bool {
        if !rect.valid(self.config.width_tiles, self.config.height_tiles) {
            return false;
        }
        let Ok(area) = aoe_core::WorldRect::from_tiles(rect) else {
            return false;
        };
        let chunk = |at: i32| at.div_euclid(aoe_core::SPATIAL_CHUNK_TILES);
        (chunk(rect.min.y)..=chunk(rect.max.y - 1)).any(|y| {
            (chunk(rect.min.x)..=chunk(rect.max.x - 1)).any(|x| {
                self.chunks
                    .get(&aoe_core::ChunkCoord { x, y })
                    .is_some_and(|bucket| {
                        bucket.iter().any(|&id| {
                            self.lookup.get(&id).is_some_and(|&index| {
                                area.contains(self.units[index].state.position)
                            }) && !self.embarked(id)
                        })
                    })
            })
        })
    }

    pub(super) fn validate_footprint(
        &self,
        player: PlayerId,
        footprint: TileRect,
    ) -> Result<(), EconomyError> {
        if self.rect_has_unit(footprint) {
            return Err(EconomyError::InvalidFootprint);
        }
        self.validate_footprint_ground(player, footprint)?;
        self.validate_dry_footprint(footprint)
    }

    /// DE: no building stands on shallows. Wall and road segments and gates
    /// check the ground only, so they may still cross a ford; docks have their
    /// own shore rule.
    pub(super) fn validate_dry_footprint(&self, footprint: TileRect) -> Result<(), EconomyError> {
        let Terrain::Map { generator, .. } = &self.terrain else {
            return Ok(());
        };
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                // Walk data and water kind only: a prepared map answers from
                // its pages instead of composing every footprint tile.
                let shallow = generator
                    .shallows_at_with_cancel(TileCoord::new(x, y), &|| false)
                    .map_err(GameWorldError::Environment)?;
                if shallow {
                    return Err(EconomyError::InvalidFootprint);
                }
            }
        }
        Ok(())
    }

    /// Terrain, resource, relic and building checks only: ordered foundations may
    /// stand on units, which step aside (see `construction::clearance`).
    pub(super) fn validate_footprint_ground(
        &self,
        player: PlayerId,
        footprint: TileRect,
    ) -> Result<(), EconomyError> {
        if !footprint.valid(self.config.width_tiles, self.config.height_tiles)
            || self
                .ground_relics()
                .any(|(_, at)| footprint.contains(at.tile_floor()))
        {
            return Err(EconomyError::InvalidFootprint);
        }
        // The maintained tile index includes nonblocking Farms, open gates and
        // Town Center arches, so placement still reserves their full footprint.
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                let tile = TileCoord::new(x, y);
                if self.building_at_for(player, tile).is_some()
                    || self.economy.blocked_tiles.contains(&tile)
                    || !self
                        .terrain
                        .passable_with_cancel(tile, self.config, &|| false)
                        .map_err(GameWorldError::Environment)?
                {
                    return Err(EconomyError::InvalidFootprint);
                }
                // Live passability already includes the resource overlay.
                // Immutable node records remain present after exhaustion.
            }
        }
        Ok(())
    }

    pub fn place_town_center(
        &mut self,
        player: PlayerId,
        origin: TileCoord,
    ) -> Result<EntityId, EconomyError> {
        if self.economy.buildings.len() >= self.economy.limits.buildings
            || (!self.economy.players.contains_key(&player)
                && self.economy.players.len() >= self.economy.limits.players)
        {
            return Err(EconomyError::Capacity);
        }
        let side = VILLAGE_RULES.town_center_side;
        let footprint = TileRect::new(
            origin,
            TileCoord::new(origin.x.saturating_add(side), origin.y.saturating_add(side)),
        );
        self.validate_footprint(player, footprint)?;
        self.insert_building(player, BuildingKind::TownCenter, footprint, true)
    }

    /// Runs a bulk load (a restore, a seeded start) and counts the population
    /// space of each owner it touched once, at its end. A count per building
    /// reads all the owner's houses again: the square of a town's size.
    /// A load inside a load leaves its owners to the outer one.
    pub(in crate::game_world) fn count_housing_once<R>(
        &mut self,
        load: impl FnOnce(&mut Self) -> R,
    ) -> R {
        if self.economy.housing_due.is_some() {
            return load(self);
        }
        self.economy.housing_due = Some(BTreeSet::new());
        let batch = HousingBatch(self);
        load(&mut *batch.0)
    }

    /// Population space one finished building of `kind` gives `player`.
    pub(crate) fn housing_support(&self, player: PlayerId, kind: BuildingKind) -> u16 {
        if kind.is_imported() {
            self.civilisation_rules(player)
                .and_then(|rules| {
                    rules
                        .imported_buildings()
                        .find(|&(imported, _)| imported == kind)
                })
                .map_or(0, |(_, row)| row.population_support)
        } else {
            super::buildings::BUILDING_RULES[kind as usize].population_support
        }
    }

    /// A building of `kind` became finished (`added`) or a finished one left
    /// the world: moves the owner's space by its share instead of reading
    /// every house again. Kinds that house nobody change nothing.
    pub(crate) fn housing_changed(&mut self, player: PlayerId, kind: BuildingKind, added: bool) {
        let support = u32::from(self.housing_support(player, kind));
        if support == 0 {
            return;
        }
        if let Some(due) = &mut self.economy.housing_due {
            due.insert(player);
            return;
        }
        if let Some(state) = self.economy.players.get_mut(&player) {
            state.population_cap = if added {
                state.population_cap.saturating_add(support)
            } else {
                state.population_cap.saturating_sub(support)
            };
        }
        self.wake_player_training(player);
    }

    /// Housing space from completed owned buildings, with saturating arithmetic.
    /// Counts them all: for a bulk load, a transfer, or a check of the
    /// running total kept by `housing_changed`.
    pub(crate) fn refresh_population_cap(&mut self, player: PlayerId) {
        if let Some(due) = &mut self.economy.housing_due {
            due.insert(player);
            return;
        }
        self.economy.note_housing_read(player);
        // Only the player's own buildings of the kinds that house people,
        // through the per-kind index: walls, roads and farms (most of a big
        // kingdom) were summed at zero on every placement.
        let built_in = super::buildings::BUILDING_RULES
            .iter()
            .map(|rules| (rules.kind, rules.population_support));
        let imported = self
            .civilisation_rules(player)
            .into_iter()
            .flat_map(|rules| rules.imported_buildings())
            .map(|(kind, row)| (kind, row.population_support));
        let cap = built_in
            .chain(imported)
            .filter(|&(_, capacity)| capacity > 0)
            .flat_map(|(kind, capacity)| {
                self.player_buildings_of(player, kind)
                    .filter(|building| building.is_complete())
                    .map(move |_| u32::from(capacity))
            })
            .fold(0_u32, u32::saturating_add);
        if let Some(state) = self.economy.players.get_mut(&player) {
            state.population_cap = cap;
        }
        self.wake_player_training(player);
    }

    pub(super) fn open_town_center_arches(&mut self, footprint: TileRect) {
        let Some(solid) = BuildingKind::TownCenter.collision_rect(footprint, true) else {
            return;
        };
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                let tile = TileCoord::new(x, y);
                if !solid.contains(tile) {
                    self.economy.blocked_tiles.remove(&tile);
                    if let Terrain::Map { overlay, .. } = &mut self.terrain {
                        overlay.remove_footprint(TileRect::from_xywh(x, y, 1, 1));
                    }
                }
            }
        }
        self.collision_opened(footprint);
    }

    /// Bounded local placement around the certified start, favoring inland
    /// clearings near real trees. The scout remains close to the town center.
    pub fn initialize_village(
        &mut self,
        player: PlayerId,
        start: TileCoord,
    ) -> Result<EntityId, EconomyError> {
        if self.player_buildings(player).next().is_some() {
            return Err(EconomyError::AlreadyStarted);
        }
        if self.economy.buildings.len() >= self.economy.limits.buildings
            || (!self.economy.players.contains_key(&player)
                && self.economy.players.len() >= self.economy.limits.players)
            || self
                .next_entity_id
                .saturating_add(u64::from(VILLAGE_RULES.starting_villagers) + 1)
                > u64::from(crate::game_world::wildlife::HERD_RECRUIT_ID_START)
        {
            return Err(EconomyError::Capacity);
        }
        let radius = VILLAGE_RULES.start_search_radius_tiles;
        let preferred = TileCoord::new(start.x.saturating_add(1), start.y.saturating_add(1));
        let mut candidates = Vec::new();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                candidates.push(TileCoord::new(
                    start.x.saturating_add(dx),
                    start.y.saturating_add(dy),
                ));
            }
        }
        candidates.sort_by_key(|tile| {
            (
                usize::from(*tile != preferred),
                distance_squared(*tile, start),
                tile.y,
                tile.x,
            )
        });
        self.rank_start_sites(player, &mut candidates, start)?;
        let side = VILLAGE_RULES.town_center_side;
        let start_is_free = self.tile_free(start);
        let mut selected = None;
        for origin in candidates {
            let rect = TileRect::new(
                origin,
                TileCoord::new(origin.x.saturating_add(side), origin.y.saturating_add(side)),
            );
            let mut preserve_start = start_is_free
                && !rect.contains(start)
                && distance_squared(
                    start,
                    TileCoord::new(origin.x + side / 2, origin.y + side / 2),
                ) <= 64;
            match self.validate_footprint(player, rect) {
                Ok(()) => {}
                Err(EconomyError::InvalidFootprint) => continue,
                Err(error) => return Err(error),
            }
            let mut perimeter = self.village_spawns(rect, preserve_start.then_some(start));
            if preserve_start && perimeter.len() < usize::from(VILLAGE_RULES.starting_villagers) {
                preserve_start = false;
                perimeter = self.village_spawns(rect, None);
            }
            let required =
                usize::from(VILLAGE_RULES.starting_villagers) + usize::from(!preserve_start);
            if perimeter.len() >= required {
                selected = Some((origin, perimeter, preserve_start));
                break;
            }
        }
        let (origin, mut perimeter, preserve_start) =
            selected.ok_or(EconomyError::InvalidFootprint)?;
        let scout_tile = if preserve_start {
            start
        } else {
            perimeter.remove(0)
        };
        // Put the scout first in the shared allocator so the existing client's
        // primary unit and default unit id remain the scout.
        let kind = self
            .civilisation_rules(player)
            .map_or(UnitKind::Scout, |rules| rules.starting_scout());
        let scout = self.spawn_kind(player, kind, position(scout_tile)?)?;
        self.place_town_center(player, origin)?;
        let stockpile = self.civilisation_starting_stockpile(player);
        if let Some(state) = self.economy.players.get_mut(&player) {
            state.stockpile = stockpile;
            state.clear_funded_shortage();
        }
        for tile in perimeter
            .into_iter()
            .take(usize::from(VILLAGE_RULES.starting_villagers))
        {
            self.spawn_villager(player, position(tile)?)?;
        }
        // The village already stands (Town Center, villagers): a kit that cannot
        // be placed in full must not fail the start, or a host that retries
        // another site would meet `AlreadyStarted` with a half-made village.
        let partial_before_kit = self.partial_kits;
        match self.initialize_starting_kit(
            TileRect::new(origin, TileCoord::new(origin.x + side, origin.y + side)),
            scout_tile,
        ) {
            Ok(()) | Err(EconomyError::InvalidFootprint) => {}
            Err(error) => return Err(error),
        }
        let short_herds = self.initialize_wildlife(
            TileCoord::new(origin.x + side / 2, origin.y + side / 2),
            scout_tile,
        );
        // A village short of its guaranteed boar/deer food is partial too, but
        // is counted once even when its resource kit was already partial.
        if short_herds > 0 && self.partial_kits == partial_before_kit {
            self.partial_kits += 1;
            eprintln!(
                "village near {origin:?} is partial: {short_herds} guaranteed wildlife herds unplaced"
            );
        }
        self.grant_automatic_research(player, &mut Vec::new());
        self.remember_visible_resources();
        Ok(scout)
    }
    fn village_spawns(&self, footprint: TileRect, scout: Option<TileCoord>) -> Vec<TileCoord> {
        let edge = perimeter(footprint);
        let roots = scout.map_or_else(|| edge.clone(), |tile| vec![tile]);
        let center = TileCoord::new(footprint.min.x + 2, footprint.min.y + 2);
        let mut surveyed = BTreeSet::<TileCoord>::new();
        let mut best = Vec::new();
        for root in roots {
            if !self.tile_passable(root) || surveyed.contains(&root) {
                continue;
            }
            let mut reached = BTreeSet::from([root]);
            let mut queue = VecDeque::from([root]);
            while let Some(tile) = queue.pop_front() {
                for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                    let next = TileCoord::new(tile.x + dx, tile.y + dy);
                    if next.x.abs_diff(center.x) > 8
                        || next.y.abs_diff(center.y) > 8
                        || footprint.contains(next)
                        || reached.contains(&next)
                        || !self.tile_passable(next)
                        || !self.terrain.crossable(tile, next, self.config)
                    {
                        continue;
                    }
                    reached.insert(next);
                    queue.push_back(next);
                }
            }
            surveyed.extend(&reached);
            let mut free = reached
                .into_iter()
                .filter(|tile| Some(*tile) != scout && self.tile_free(*tile))
                .collect::<Vec<_>>();
            free.sort_by_key(|tile| {
                (
                    !edge.contains(tile),
                    distance_squared(*tile, center),
                    tile.y,
                    tile.x,
                )
            });
            // Keep the original canonical perimeter order when it has room.
            let mut perimeter = edge
                .iter()
                .copied()
                .filter(|tile| free.contains(tile))
                .collect::<Vec<_>>();
            perimeter.extend(free.into_iter().filter(|tile| !edge.contains(tile)));
            if perimeter.len() > best.len() {
                best = perimeter;
            }
            if best.len()
                >= usize::from(VILLAGE_RULES.starting_villagers) + usize::from(scout.is_none())
            {
                break;
            }
        }
        best
    }
}

mod geometry;
pub(crate) use geometry::{adjacent, distance_squared, perimeter, position};
