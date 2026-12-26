//! Supplemental trees use exactly the forest's source/stand selection.
use super::*;

impl MapChunkGenerator {
    pub fn starting_tree_at(
        &self,
        position: TileCoord,
    ) -> Result<Option<ResourceNode>, EnvironmentPageError> {
        if let Some(cut) = &self.cut {
            let Some(global) = cut.global(position) else {
                return Ok(None);
            };
            // A starting tree carries its tile and species in its ID: make it anew for this tile.
            return Ok(cut.source.starting_tree_at(global)?.and_then(|node| {
                ResourceNode::starting_tree(position, node.starting_visual_family())
            }));
        }
        let Some(base) = self.base_physical_tile_with_cancel(position, &|| false)? else {
            return Ok(None);
        };
        let family = families::source_tree_family(
            self.geography_key,
            self.procedural_seed,
            self.source_biome_class_with_cancel(position, &|| false)?,
            families::TreeSite {
                biome: base.biome,
                material: surface::material(
                    base,
                    0,
                    self.ground_cover(
                        position,
                        base.geographic_height_centimeters,
                        base.biome,
                        &|| false,
                    )?,
                ),
                height_centimeters: base.geographic_height_centimeters,
            },
            position,
        );
        Ok(ResourceNode::starting_tree(position, family))
    }
}
