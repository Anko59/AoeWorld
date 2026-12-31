//! Every completed seat competes, including a vacant one. Listings need
//! the whole partition. A transfer only needs to know which sites go
//! with the selected seats. Both use the same walking costs within
//! office reach and the same directed regions beyond it.
use super::{Field, GameWorld, field, ground, neighbors, page};
use crate::Terrain;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::{
    CHUNK_TILES, LandBucket, MapRegionGround, RegionChunk, RegionGround, RegionTile, Regions,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

mod near;
mod regions;
mod selected;
mod straight;
pub(super) use regions::Atlas;
pub(super) use selected::Walks;

type Claim = (u32, EntityId);
const AREA: usize = (CHUNK_TILES * CHUNK_TILES) as usize;
/// Ground this far round the buildings is labelled with theirs: a walk
/// between two of them may go round a lake or a ridge.
const LABEL_MARGIN: i32 = 4 * CHUNK_TILES;

impl GameWorld {
    /// Resolve once before changing a building, gate or unit. Never consult
    /// exploration or province membership. Equal distances favour lower ids.
    pub(in crate::game_world) fn domain_owners(
        &self,
        player: PlayerId,
        seats: &[(EntityId, TileRect)],
        targets: impl Iterator<Item = TileCoord>,
    ) -> Option<(BTreeMap<TileCoord, EntityId>, u64)> {
        let targets = targets.collect::<BTreeSet<_>>();
        let ground = Ground::new(self, player);
        let (mut nearest, _) = near::claims(&ground, seats, &targets);
        let far: Vec<_> = targets
            .into_iter()
            .filter(|t| !nearest.contains_key(t))
            .collect();
        if !far.is_empty() && !seats.is_empty() {
            let config = self.config;
            let mut regions =
                Regions::new(config.width_tiles, config.height_tiles, LandBucket::Small);
            ground.distant(&mut regions, seats, far, &mut nearest, false);
        }
        let owners = nearest
            .into_iter()
            .map(|(tile, (_, id))| (tile, id))
            .collect();
        ground.available().then_some((owners, ground.tiles.get()))
    }
}

impl GameWorld {
    /// Label the ground a handover searches, before the clock of a loaded
    /// game starts: its first captures otherwise each labelled a part of the
    /// map inside a tick. That is the ground the buildings span, not the map,
    /// which is mostly empty. A new game labels as its realms grow.
    pub fn label_handover_ground(&self, cancelled: &dyn Fn() -> bool) {
        if !matches!(self.terrain, Terrain::Map { .. }) {
            return;
        }
        let corners = |b: &crate::GameBuilding| (b.footprint.min, b.footprint.max);
        let Some((min, max)) =
            self.economy
                .buildings
                .values()
                .map(corners)
                .reduce(|(min, max), (from, to)| {
                    (
                        TileCoord::new(min.x.min(from.x), min.y.min(from.y)),
                        TileCoord::new(max.x.max(to.x), max.y.max(to.y)),
                    )
                })
        else {
            return;
        };
        let area = (
            TileCoord::new(min.x - LABEL_MARGIN, min.y - LABEL_MARGIN),
            TileCoord::new(max.x + LABEL_MARGIN, max.y + LABEL_MARGIN),
        );
        // Gates differ by player; a handover of another relabels their chunks.
        let mut ground = Ground::new(self, PlayerId(0));
        // What the walking cache holds was warmed for the zones: leave it.
        ground.kept = false;
        self.economy
            .walking
            .atlas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .with(&ground, |regions| {
                regions.load_area(&ground, area, cancelled)
            });
    }
}

/// Exact on open ground and a lower bound everywhere else.
fn distance(a: TileCoord, b: TileCoord) -> u32 {
    let (x, y) = (a.x.abs_diff(b.x), a.y.abs_diff(b.y));
    x.min(y) * u32::from(field::DIAGONAL) + x.abs_diff(y) * u32::from(field::ORTHOGONAL)
}

struct Ground<'a> {
    world: &'a GameWorld,
    player: PlayerId,
    region: Option<MapRegionGround<'a>>,
    overlay: Option<&'a aoe_map::ResourceOverlay>,
    tiles: Cell<u64>,
    /// Whether sampled terrain stays in the walking cache.
    kept: bool,
}

impl<'a> Ground<'a> {
    fn new(world: &'a GameWorld, player: PlayerId) -> Self {
        let (region, overlay) = match &world.terrain {
            Terrain::Uniform(_) => (None, None),
            Terrain::Map { generator, overlay } => (
                Some(MapRegionGround::new(generator, overlay, &|| false)),
                Some(overlay),
            ),
        };
        Self {
            world,
            player,
            region,
            overlay,
            tiles: Cell::new(0),
            kept: true,
        }
    }

    fn distant(
        &self,
        regions: &mut Regions,
        seats: &[(EntityId, TileRect)],
        targets: Vec<TileCoord>,
        owners: &mut BTreeMap<TileCoord, Claim>,
        grouped: bool,
    ) {
        if self.region.is_none()
            && self.world.economy.walking.walls.is_empty()
            && self.world.economy.gate_tiles.is_empty()
        {
            for tile in targets {
                if let Some(claim) = seats
                    .iter()
                    .map(|&(id, site)| (distance(field::center(site), tile), id))
                    .min()
                {
                    owners.insert(tile, claim);
                }
            }
            return;
        }

        let mut approaches = BTreeMap::<_, Vec<_>>::new();
        for tile in targets {
            if regions.local_ground(self, tile).is_some() {
                approaches.entry(tile).or_default().push(tile);
            } else {
                // A wall or a shore belongs to the nearest reachable side.
                for side in neighbors(tile) {
                    if regions.local_ground(self, side).is_some() {
                        approaches.entry(side).or_default().push(tile);
                    }
                }
            }
        }
        if approaches.is_empty() {
            return;
        }
        let mut sources = Vec::new();
        for &(id, site) in seats {
            for exit in super::super::super::placement::perimeter(site) {
                let (x, y) = page(exit, CHUNK_TILES);
                let centre = TileCoord::new(
                    x * CHUNK_TILES + CHUNK_TILES / 2,
                    y * CHUNK_TILES + CHUNK_TILES / 2,
                );
                let cost = distance(field::center(site), exit) + distance(exit, centre);
                sources.push((exit, cost, id.0));
            }
        }
        let goals: Vec<_> = approaches.keys().copied().collect();
        let claims = if grouped {
            regions.nearest_scattered(self, &sources, &goals)
        } else {
            regions.nearest_regions(self, &sources, &goals)
        };
        for (side, (cost, id)) in claims {
            for &tile in &approaches[&side] {
                let claim = (cost, EntityId(id));
                let best = owners.entry(tile).or_insert(claim);
                *best = (*best).min(claim);
            }
        }
    }

    /// The office terrain ignores houses and trees. Clip only the walls
    /// and hostile gates in the chunk and its one-tile halo, including
    /// their diagonal corners. Read each terrain chunk once per search.
    fn steps(&self, key: (i32, i32), size: (i32, i32)) -> [Option<u8>; AREA] {
        let walking = &self.world.economy.walking;
        let mut steps = self
            .region
            .as_ref()
            .map_or([Some(u8::MAX); AREA], |region| {
                if self.kept {
                    *walking.ground_chunk(region, key, size)
                } else {
                    region.territory_chunk(key, size)
                }
            });
        let (x, y) = (key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
        let bounds = TileRect::from_xywh(x, y, CHUNK_TILES, CHUNK_TILES);
        let strip = TileCoord::new(x - 1, i32::MIN)..TileCoord::new(bounds.max.x + 1, i32::MIN);
        let gates = self
            .world
            .economy
            .gate_tiles
            .range(strip.clone())
            .filter_map(|(&tile, _)| {
                (!self.world.gate_admits_owner(self.player, tile)).then_some(tile)
            });
        for wall in walking.walls.range(strip).copied().chain(gates) {
            if wall.y < y - 1 || wall.y > bounds.max.y {
                continue;
            }
            if bounds.contains(wall) {
                steps[ground::chunk_index(wall)] = None;
            }
            for from in neighbors(wall).filter(|&t| bounds.contains(t)) {
                if let Some(mask) = &mut steps[ground::chunk_index(from)] {
                    *mask &= !field::barrier_bits(from, wall, self.overlay);
                }
            }
        }
        if self.region.is_none() && (bounds.max.x > size.0 || bounds.max.y > size.1) {
            for (i, cell) in steps.iter_mut().enumerate() {
                if x + i as i32 % CHUNK_TILES >= size.0 || y + i as i32 / CHUNK_TILES >= size.1 {
                    *cell = None;
                }
            }
        }
        steps
    }
}

impl RegionGround for Ground<'_> {
    fn available(&self) -> bool {
        self.region
            .as_ref()
            .is_none_or(|region| region.error().is_none())
    }

    fn apart(&self, from: TileCoord, to: TileCoord) -> bool {
        self.region
            .as_ref()
            .is_some_and(|region| region.apart(from, to))
    }

    fn chunk(&self, key: (i32, i32), size: (i32, i32)) -> Option<RegionChunk> {
        // The statistic counts the ground of the distant search only.
        self.tiles.set(self.tiles.get() + AREA as u64);
        Some(RegionChunk::from_open_steps(&self.steps(key, size)))
    }

    fn tile(&self, _: TileCoord) -> RegionTile {
        unreachable!("territory always supplies complete chunks")
    }

    fn edge_clear(&self, _: TileCoord, _: TileCoord) -> bool {
        unreachable!("territory always supplies complete chunks")
    }

    fn gate_owner(&self, _: u32) -> u32 {
        unreachable!("territory resolves gates before labelling")
    }
}

#[cfg(test)]
mod tests;
