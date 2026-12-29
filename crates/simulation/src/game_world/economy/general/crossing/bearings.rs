//! Share common prefixes of the legal bridge rasters. Stop a whole group
//! of bearings at its first dry tile instead of tracing each line anew.
use super::*;
use std::sync::OnceLock;

#[derive(Default)]
struct Bearing {
    end: bool,
    steps: BTreeMap<TileCoord, Bearing>,
}

fn bearings() -> &'static Bearing {
    static ALL: OnceLock<Bearing> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut root = Bearing::default();
        let origin = TileCoord::new(41, 41);
        for y in 0..=82 {
            for x in 0..=82 {
                let Some(span) = BridgeSpan::new(origin, TileCoord::new(x, y)) else {
                    continue;
                };
                let mut tiles = span.tiles();
                if span.to == origin {
                    tiles.reverse();
                }
                let mut node = &mut root;
                for tile in tiles.into_iter().skip(1) {
                    let offset = TileCoord::new(tile.x - origin.x, tile.y - origin.y);
                    node = node.steps.entry(offset).or_default();
                }
                node.end = true;
            }
        }
        root
    })
}

impl GameWorld {
    pub(super) fn far_banks(&mut self, bank: TileCoord, limit: u64) -> (bool, Vec<TileCoord>) {
        let mut ends = Vec::new();
        let Terrain::Map { generator, .. } = &self.terrain else {
            return (false, ends);
        };
        let mut wet = false;
        let mut stack = vec![bearings()];
        while let Some(node) = stack.pop() {
            for (offset, child) in &node.steps {
                if self.economy.generals.survey_work >= limit {
                    return (wet, ends);
                }
                self.economy.generals.survey_work += 1;
                let tile = TileCoord::new(bank.x + offset.x, bank.y + offset.y);
                if !self.tile_on_map(tile) {
                    continue;
                }
                match generator.water_at_with_cancel(tile, &|| false) {
                    Ok(Some(WaterKind::None)) if child.end => ends.push(tile),
                    Ok(Some(water)) if water != WaterKind::None => {
                        wet = true;
                        stack.push(child);
                    }
                    _ => {}
                }
            }
        }
        (wet, ends)
    }
}
