//! Conquest and land deals divide the realm by all its seats, including
//! vacant ones. Within office reach reuse the office's weighted walking
//! field. Distant sites share one directed search over terrain regions.
use super::{Field, GameWorld, field, ground, neighbors, page};
use crate::Terrain;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::{
    CHUNK_TILES, LandBucket, MapRegionGround, RegionChunk, RegionGround, RegionTile, Regions,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

type Claim = (u32, EntityId);
const AREA: usize = (CHUNK_TILES * CHUNK_TILES) as usize;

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
        let mut nearest = BTreeMap::<TileCoord, Claim>::new();
        for &(id, origin) in seats {
            let bounds = Field::bounds(self, origin);
            let strip =
                TileCoord::new(bounds.min.x, i32::MIN)..TileCoord::new(bounds.max.x, i32::MIN);
            let mut local = targets
                .range(strip)
                .copied()
                .filter(|&t| bounds.contains(t))
                .peekable();
            if local.peek().is_none() {
                continue;
            }
            let terrain = field::TerrainKey::new(self, player, origin, bounds);
            let field = Field::new(self, terrain)?;
            for tile in local {
                if let Some(distance) = field.cost(tile) {
                    let claim = (u32::from(distance), id);
                    let best = nearest.entry(tile).or_insert(claim);
                    *best = (*best).min(claim);
                }
            }
        }
        let far: Vec<_> = targets
            .into_iter()
            .filter(|t| !nearest.contains_key(t))
            .collect();
        let ground = Ground::new(self, player);
        if !far.is_empty() && !seats.is_empty() {
            ground.distant(seats, far, &mut nearest);
        }
        let owners = nearest
            .into_iter()
            .map(|(tile, (_, id))| (tile, id))
            .collect();
        ground.available().then_some((owners, ground.tiles.get()))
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
        }
    }

    fn distant(
        &self,
        seats: &[(EntityId, TileRect)],
        targets: Vec<TileCoord>,
        owners: &mut BTreeMap<TileCoord, Claim>,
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

        let config = self.world.config;
        let mut regions = Regions::new(config.width_tiles, config.height_tiles, LandBucket::Small);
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
        for (side, (cost, id)) in regions.nearest_regions(self, &sources, &goals) {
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
        self.tiles.set(self.tiles.get() + AREA as u64);
        let walking = &self.world.economy.walking;
        let mut steps = self
            .region
            .as_ref()
            .map_or([Some(u8::MAX); AREA], |region| {
                *walking.ground_chunk(region, key, size)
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
