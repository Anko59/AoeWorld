//! Site the Monastery with the same fog-filtered relic view as a person playing the match.
use crate::context::Context;
use crate::geometry::dist2;
use crate::view::Tile;

/// Site the Monastery near a visible relic close to one of our villages.
pub(super) fn monastery_anchor(ctx: &Context<'_>) -> Option<Tile> {
    if !ctx.castle() {
        return None;
    }
    let range = collect_range_sq(ctx);
    ctx.world
        .relics()?
        .ground
        .iter()
        .flat_map(|relic| {
            let at = relic.position.tile_floor();
            let tile = (at.x, at.y);
            ctx.centers
                .iter()
                .map(move |&center| (dist2(center, tile), tile))
        })
        .filter(|(distance, _)| *distance <= range)
        .min()
        .map(|(_, tile)| tile)
}

fn collect_range_sq(ctx: &Context<'_>) -> i64 {
    i64::from(ctx.config.relic_collect_distance).pow(2)
}
