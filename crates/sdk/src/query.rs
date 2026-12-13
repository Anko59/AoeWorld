//! Queries over a [`World`]: what a bot asks before it decides.
use crate::catalog::Ground;
use crate::{
    model::{
        Animal, Building, BuildingKind, ConstructionState, Economy, ResourceKind, ResourceNode,
        Unit, UnitKind, Visibility, distance_squared,
    },
    world::World,
};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};

impl World {
    /// The unit the seat started with, whether or not it still lives.
    pub fn primary_unit_id(&self) -> EntityId {
        self.primary
    }

    /// Static rules supplied to this seat when it joined the match.
    pub fn civilisation(&self) -> Option<&crate::rules::Civilisation> {
        self.civilisation.as_deref()
    }

    /// Relics and Monasteries the current subscription can see.
    pub fn diplomacy(&self) -> Option<&aoe_protocol::DiplomacyView> {
        // Diplomacy is match-wide. Changing the camera does not reset a stance.
        self.diplomacy.as_ref()
    }

    fn hostile(&self, player: PlayerId) -> bool {
        Some(player) != self.me
            && self
                .diplomacy()
                .is_none_or(|view| view.stance(player) == aoe_protocol::DiplomaticStance::Enemy)
    }

    pub fn relics(&self) -> Option<&aoe_protocol::RelicView> {
        self.relics
            .as_ref()
            .filter(|view| view.revision == self.subscription)
    }

    /// Identifies the match; it changes when the server starts a new one.
    pub fn world_id(&self) -> u64 {
        self.world_id
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn tick_hz(&self) -> u32 {
        self.tick_hz
    }
    /// Game time in whole seconds.
    pub fn seconds(&self) -> u64 {
        self.tick / u64::from(self.tick_hz.max(1))
    }
    /// Map size in tiles (width, height).
    pub fn map_size(&self) -> (i32, i32) {
        (self.width, self.height)
    }
    /// The player this slot controls, once the first snapshot told it.
    pub fn me(&self) -> Option<PlayerId> {
        self.me
    }
    /// True once the first snapshot arrived; queries are meaningful after it.
    pub fn ready(&self) -> bool {
        self.snapshot_seen
    }
    pub fn economy(&self) -> Option<Economy> {
        self.economy.clone().map(|state| Economy { state })
    }

    fn wrap_unit(&self, state: aoe_protocol::GameplayUnitState) -> Unit {
        Unit {
            state,
            mine: Some(state.player) == self.me,
        }
    }

    pub fn unit(&self, id: EntityId) -> Option<Unit> {
        self.units.get(&id).map(|state| self.wrap_unit(*state))
    }

    /// Living units of the slot, optionally of one kind.
    pub fn my_units(&self, kind: Option<UnitKind>) -> Vec<Unit> {
        self.units
            .values()
            .map(|state| self.wrap_unit(*state))
            .filter(|unit| unit.mine && unit.alive() && kind.is_none_or(|k| unit.kind() == k))
            .collect()
    }

    /// Living own units of `kind` that are doing nothing.
    pub fn idle_units(&self, kind: Option<UnitKind>) -> Vec<Unit> {
        self.my_units(kind).into_iter().filter(Unit::idle).collect()
    }

    /// Hostile units visible right now.
    pub fn visible_enemies(&self) -> Vec<Unit> {
        self.units
            .values()
            .filter(|state| self.hostile(state.player))
            .map(|state| self.wrap_unit(*state))
            .filter(Unit::alive)
            .collect()
    }

    /// Neutral contacts in the same fog-filtered view as enemy units. Combat
    /// queries continue to exclude them, even if they are visible.
    pub fn visible_neutrals(&self) -> Vec<Unit> {
        use aoe_protocol::DiplomaticStance::Neutral;
        let Some(view) = self.diplomacy() else {
            return Vec::new();
        };
        if !view.seats.iter().any(|seat| seat.stance == Neutral) {
            return Vec::new();
        }
        self.units
            .values()
            .filter(|state| view.stance(state.player) == Neutral)
            .map(|state| self.wrap_unit(*state))
            .filter(Unit::alive)
            .collect()
    }

    fn wrap_building(&self, state: &aoe_protocol::GameplayBuildingState) -> Building {
        let mine = Some(state.player) == self.me;
        let f = state.footprint;
        let visible = mine
            || (f.min.y..f.max.y).any(|y| {
                (f.min.x..f.max.x)
                    .any(|x| self.fog.visibility(TileCoord::new(x, y)) == Visibility::Visible)
            });
        Building {
            state: state.clone(),
            mine,
            visible,
        }
    }

    pub fn building(&self, id: EntityId) -> Option<Building> {
        self.buildings.get(&id).map(|b| self.wrap_building(b))
    }

    /// Own buildings, foundations included, optionally of one kind.
    pub fn my_buildings(&self, kind: Option<BuildingKind>) -> Vec<Building> {
        self.buildings
            .values()
            .filter(|b| Some(b.player) == self.me && kind.is_none_or(|k| b.kind == k))
            .map(|b| self.wrap_building(b))
            .collect()
    }

    /// Own buildings that are finished.
    pub fn my_complete_buildings(&self, kind: Option<BuildingKind>) -> Vec<Building> {
        self.my_buildings(kind)
            .into_iter()
            .filter(Building::complete)
            .collect()
    }

    /// Hostile buildings the slot has seen (fog memory, possibly stale).
    pub fn known_enemy_buildings(&self) -> Vec<Building> {
        self.buildings
            .values()
            .filter(|b| self.hostile(b.player))
            .map(|b| self.wrap_building(b))
            .collect()
    }

    /// The slot's first finished Town Center.
    pub fn town_center(&self) -> Option<Building> {
        self.my_complete_buildings(Some(BuildingKind::TownCenter))
            .into_iter()
            .next()
    }

    /// Animals the slot can see (or owns).
    pub fn animals(&self) -> Vec<Animal> {
        self.animals.values().copied().collect()
    }

    pub fn projectiles(&self) -> &[crate::model::Projectile] {
        &self.projectiles
    }

    /// Every node the slot has been told about: map chunks plus the starting
    /// kit, which only the resource feed describes.
    pub(crate) fn nodes(&self) -> impl Iterator<Item = crate::catalog::Node> + '_ {
        let starting = self
            .amounts
            .range(crate::catalog::STARTING_ID_BASE..)
            .filter_map(|(id, _)| crate::catalog::Node::from_starting_id(*id));
        self.catalog.nodes.values().copied().chain(starting)
    }

    /// Resource nodes on explored tiles that still hold something, with the
    /// last amount the slot saw.
    pub fn resources(&self, kind: Option<ResourceKind>) -> Vec<ResourceNode> {
        let mut memo = None;
        self.nodes()
            .filter(|node| kind.is_none_or(|k| node.kind == k))
            .filter(|node| self.fog.visibility_memo(node.tile, &mut memo) != Visibility::Unexplored)
            .filter_map(|node| {
                let remaining = self.amounts.get(&node.id).copied().unwrap_or(node.initial);
                (remaining > 0).then_some(ResourceNode {
                    id: node.id,
                    tile: node.tile,
                    kind: node.kind,
                    remaining,
                })
            })
            .collect()
    }

    /// The explored node of `kind` closest to `from`.
    pub fn nearest_resource(&self, kind: ResourceKind, from: TileCoord) -> Option<ResourceNode> {
        self.resources(Some(kind))
            .into_iter()
            .min_by_key(|node| (distance_squared(node.tile, from), node.id))
    }

    /// How the slot sees one tile.
    pub fn visibility(&self, tile: TileCoord) -> Visibility {
        self.fog.visibility(tile)
    }

    pub fn fog(&self) -> &crate::fog::FogMemory {
        &self.fog
    }

    /// Whether ground units can stand on `tile`; `None` until its map chunk loaded.
    pub fn passable(&self, tile: TileCoord) -> Option<bool> {
        if self.bridges.bridge_connections(tile).is_some() {
            Some(true)
        } else {
            self.catalog.passable(tile)
        }
    }

    /// Chunks of map data the SDK has read so far.
    pub fn loaded_chunks(&self) -> usize {
        self.catalog.loaded_chunks()
    }

    /// A tile for a new `kind` building near `near`, or `None`: every footprint
    /// tile explored exactly (not inferred from the overview), walkable and
    /// free of resources and known buildings, with
    /// `gap` free tiles around so villagers can still pass. A top-left tile in
    /// `avoid` is never returned: a caller whose nearest site was refused asks
    /// again without it and gets the next one, not the same one forever.
    pub fn find_build_site(
        &self,
        kind: BuildingKind,
        near: TileCoord,
        max_radius: i32,
        gap: i32,
        avoid: &[TileCoord],
    ) -> Option<TileCoord> {
        if kind == BuildingKind::Bridge {
            return None;
        }
        let side = kind.side();
        let depth = kind.depth();
        // Only what overlaps the farthest candidate grown by its gap can block.
        let reach = max_radius.max(0) + side.max(depth) + gap.max(0);
        let area = TileRect::new(
            TileCoord::new(near.x - reach, near.y - reach),
            TileCoord::new(near.x + reach + 1, near.y + reach + 1),
        );
        let starting = self
            .amounts
            .range(crate::catalog::STARTING_ID_BASE..)
            .filter_map(|(id, _)| crate::catalog::Node::from_starting_id(*id))
            .filter(|node| area.contains(node.tile));
        let blocked: Vec<TileRect> = self
            .buildings
            .values()
            .map(|b| b.footprint)
            .filter(|rect| overlaps(*rect, area))
            .chain(
                self.catalog
                    .nodes_in(area)
                    .chain(starting)
                    .filter_map(|node| {
                        let remaining = self.amounts.get(&node.id).copied().unwrap_or(node.initial);
                        (remaining > 0).then(|| TileRect::from_xywh(node.tile.x, node.tile.y, 1, 1))
                    }),
            )
            .chain(self.relics().into_iter().flat_map(|view| {
                view.ground.iter().filter_map(|relic| {
                    let tile = relic.position.tile_floor();
                    area.contains(tile)
                        .then(|| TileRect::from_xywh(tile.x, tile.y, 1, 1))
                })
            }))
            .collect();
        // Refused sites outside the searched square cannot match; the rest go
        // in a set, so each candidate is one lookup, not a scan of the list.
        let avoid: std::collections::HashSet<TileCoord> = avoid
            .iter()
            .copied()
            .filter(|tile| (tile.x - near.x).abs().max((tile.y - near.y).abs()) <= max_radius)
            .collect();
        // Candidates and their footprints stay within `reach` of `near`; the
        // chunks under them are looked up once each, as the search needs them.
        let mut chunks = SiteChunks::new(self, area);
        for radius in 0..=max_radius {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs().max(dy.abs()) != radius {
                        continue;
                    }
                    let origin = TileCoord::new(near.x + dx, near.y + dy);
                    let rect = TileRect::from_xywh(origin.x, origin.y, side, depth);
                    if !avoid.contains(&origin)
                        && self.site_is_free(kind, rect, gap, &blocked, &mut chunks)
                    {
                        return Some(origin);
                    }
                }
            }
        }
        None
    }

    fn site_is_free(
        &self,
        kind: BuildingKind,
        rect: TileRect,
        gap: i32,
        blocked: &[TileRect],
        chunks: &mut SiteChunks<'_>,
    ) -> bool {
        if rect.min.x < 2
            || rect.min.y < 2
            || rect.max.x > self.width - 2
            || rect.max.y > self.height - 2
        {
            return false;
        }
        let (mut dry, mut wet) = (false, false);
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let (explored, ground) = chunks.tile(TileCoord::new(x, y));
                if !explored {
                    return false;
                }
                let Some(ground) = ground else {
                    return false;
                };
                if kind == BuildingKind::Dock {
                    let (land, water) = (ground.dry(), ground.water());
                    if !land && !water {
                        return false;
                    }
                    dry |= land;
                    wet |= water;
                } else if !ground.passable() {
                    return false;
                }
            }
        }
        if kind == BuildingKind::Dock && !(dry && wet) {
            return false;
        }
        let grown = TileRect::new(
            TileCoord::new(rect.min.x - gap, rect.min.y - gap),
            TileCoord::new(rect.max.x + gap, rect.max.y + gap),
        );
        !blocked.iter().any(|other| overlaps(*other, grown))
    }

    /// Own foundations that are not finished and have no one building them.
    pub fn unfinished_buildings(&self) -> Vec<Building> {
        self.my_buildings(None)
            .into_iter()
            .filter(|b| b.state.construction == ConstructionState::UnderConstruction)
            .collect()
    }
}

/// The fog and ground chunks under one build-site search, each looked up the
/// first time a tile in it is read: a tile read is then an array index, not
/// two ordered-map walks.
struct SiteChunks<'a> {
    world: &'a World,
    /// Chunk coordinates of the first cached chunk, and the cache's width.
    first: (i32, i32),
    width: i32,
    cache: Vec<Option<ChunkPair<'a>>>,
}

/// One chunk's exact-fog bits (`None`: never seen) and ground (`None`: unread).
type ChunkPair<'a> = (Option<&'a [u8; 1024]>, Option<&'a [Ground; 1024]>);

impl<'a> SiteChunks<'a> {
    const SIDE: i32 = 32;

    /// A lazy cache of the chunks under `area`, clipped to the map.
    fn new(world: &'a World, area: TileRect) -> Self {
        let chunk = |t: i32| t.max(0).div_euclid(Self::SIDE);
        let (x, y) = (chunk(area.min.x), chunk(area.min.y));
        let last = |t: i32, side: i32| chunk((t - 1).min(side - 1));
        let (cols, rows) = (
            last(area.max.x, world.width) - x + 1,
            last(area.max.y, world.height) - y + 1,
        );
        Self {
            world,
            first: (x, y),
            width: cols.max(0),
            cache: vec![None; (cols.max(0) * rows.max(0)) as usize],
        }
    }

    /// Whether `tile` is explored exactly, and its ground if that chunk is read.
    /// `tile` lies inside the map: the caller has rejected edge sites.
    fn tile(&mut self, tile: TileCoord) -> (bool, Option<Ground>) {
        let key = (tile.x.div_euclid(Self::SIDE), tile.y.div_euclid(Self::SIDE));
        let slot = (key.1 - self.first.1) * self.width + key.0 - self.first.0;
        let world = self.world;
        let (fog, ground) = *self.cache[slot as usize]
            .get_or_insert_with(|| (world.fog.exact_chunk(key), world.catalog.ground_chunk(key)));
        let at =
            (tile.y.rem_euclid(Self::SIDE) * Self::SIDE + tile.x.rem_euclid(Self::SIDE)) as usize;
        let explored = world.fog.disabled() || fog.is_some_and(|bits| bits[at] != 0);
        (explored, ground.map(|tiles| tiles[at]))
    }
}

/// Whether two tile rectangles share a tile.
fn overlaps(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}
