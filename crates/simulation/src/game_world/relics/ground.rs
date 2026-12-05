use aoe_core::{EntityId, SPATIAL_CHUNK_TILES, TileCoord, TileRect, WorldPosition};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

/// Ground relic locations with an index for local observations. A checkpoint
/// stores the locations and rebuilds the index on read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GroundRelics {
    positions: BTreeMap<EntityId, WorldPosition>,
    chunks: BTreeMap<TileCoord, BTreeSet<EntityId>>,
}

fn chunk(at: TileCoord) -> TileCoord {
    TileCoord::new(
        at.x.div_euclid(SPATIAL_CHUNK_TILES),
        at.y.div_euclid(SPATIAL_CHUNK_TILES),
    )
}

impl GroundRelics {
    pub(super) fn insert(&mut self, id: EntityId, at: WorldPosition) {
        self.remove(&id);
        self.positions.insert(id, at);
        self.chunks
            .entry(chunk(at.tile_floor()))
            .or_default()
            .insert(id);
    }

    pub(super) fn remove(&mut self, id: &EntityId) {
        let Some(at) = self.positions.remove(id) else {
            return;
        };
        let key = chunk(at.tile_floor());
        if let Some(ids) = self.chunks.get_mut(&key) {
            ids.remove(id);
            if ids.is_empty() {
                self.chunks.remove(&key);
            }
        }
    }

    pub(super) fn in_rect(
        &self,
        area: TileRect,
    ) -> impl Iterator<Item = (EntityId, WorldPosition)> + '_ {
        let first = chunk(area.min);
        let last = chunk(TileCoord::new(
            area.max.x.saturating_sub(1),
            area.max.y.saturating_sub(1),
        ));
        (first.y..=last.y)
            .flat_map(move |y| (first.x..=last.x).map(move |x| TileCoord::new(x, y)))
            .flat_map(|key| self.chunks.get(&key).into_iter().flatten())
            .filter_map(move |id| {
                let at = *self.positions.get(id)?;
                area.contains(at.tile_floor()).then_some((*id, at))
            })
    }
}

impl std::ops::Deref for GroundRelics {
    type Target = BTreeMap<EntityId, WorldPosition>;

    fn deref(&self) -> &Self::Target {
        &self.positions
    }
}

impl Serialize for GroundRelics {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.positions.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GroundRelics {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let positions = BTreeMap::<EntityId, WorldPosition>::deserialize(deserializer)?;
        let mut chunks = BTreeMap::<_, BTreeSet<_>>::new();
        for (&id, at) in &positions {
            chunks.entry(chunk(at.tile_floor())).or_default().insert(id);
        }
        Ok(Self { positions, chunks })
    }
}
