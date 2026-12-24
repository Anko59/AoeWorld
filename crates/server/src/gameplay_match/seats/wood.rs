use super::{GameWorld, GameWorldError, MatchError, TileCoord};
use aoe_simulation::Terrain;
/// Immutable natural wood in the 65-by-65 tile square around a start. Standard
/// kit resources are simulation records and never enter this source count.
pub(in crate::gameplay_match) fn natural_wood_near(
    world: &GameWorld,
    at: TileCoord,
) -> Result<usize, MatchError> {
    let Terrain::Map { generator, .. } = world.terrain() else {
        return Ok(0);
    };
    let config = world.config();
    let mut count = 0;
    for y in ((at.y - 32).max(0) / aoe_map::CHUNK_TILES)
        ..=((at.y + 32).min(config.height_tiles - 1) / aoe_map::CHUNK_TILES)
    {
        for x in ((at.x - 32).max(0) / aoe_map::CHUNK_TILES)
            ..=((at.x + 32).min(config.width_tiles - 1) / aoe_map::CHUNK_TILES)
        {
            let chunk = generator
                .landscape_chunk_with_cancel(x, y, &|| false)
                .map_err(GameWorldError::Environment)?;
            count += chunk
                .resources
                .iter()
                .filter(|r| {
                    r.node.kind == aoe_map::ResourceKind::Wood
                        && (r.node.tile.x - at.x)
                            .abs()
                            .max((r.node.tile.y - at.y).abs())
                            <= 32
                })
                .count();
        }
    }
    Ok(count)
}
