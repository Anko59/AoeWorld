//! Distances, tiles and small questions about the world.
use aoe_sdk::{BuildingKind, TileCoord, TileRect, World, distance_squared};

/// An enemy to reckon with. `can_auto_scout` is true for every rider, Knights too: only in the
/// first quarter hour, before anybody has a Knight, does a lone rider mean a scout.
pub(super) fn dangerous(world: &World, e: &aoe_sdk::Unit) -> bool {
    // Eagles scout on foot (class 6) and are an army like any other.
    let rider = e.state.can_auto_scout && e.state.kind.default_class() != Some(6);
    e.is_military() && !(rider && world.seconds() < 900)
}

/// The public table is built anew on every question.
pub(super) fn table() -> &'static [aoe_sdk::rules::Technology] {
    static ROWS: std::sync::OnceLock<Vec<aoe_sdk::rules::Technology>> = std::sync::OnceLock::new();
    ROWS.get_or_init(aoe_sdk::rules::technologies)
}

/// What keeps a realm in the game.
pub(super) fn trains(kind: BuildingKind) -> bool {
    use BuildingKind as B;
    matches!(
        kind,
        B::TownCenter
            | B::Barracks
            | B::ArcheryRange
            | B::Stable
            | B::SiegeWorkshop
            | B::Castle
            | B::Dock
            | B::Monastery
            | B::Market
            | B::Wonder
    )
}

pub(super) fn around(tile: TileCoord, radius: i32) -> TileRect {
    TileRect::new(
        TileCoord::new(tile.x - radius, tile.y - radius),
        TileCoord::new(tile.x + radius + 1, tile.y + radius + 1),
    )
}

/// Whether two tiles are at most `reach` tiles apart.
pub(super) fn near(a: TileCoord, b: TileCoord, reach: i32) -> bool {
    distance_squared(a, b) <= i64::from(reach) * i64::from(reach)
}

pub(super) fn gap(a: TileCoord, b: TileCoord) -> f64 {
    (distance_squared(a, b) as f64).sqrt()
}

/// The tile `steps` tiles from `from` on the way to `to`.
pub(super) fn toward(from: TileCoord, to: TileCoord, steps: i32) -> TileCoord {
    let part = f64::from(steps) / gap(from, to).max(1.0);
    TileCoord::new(
        from.x + (f64::from(to.x - from.x) * part).round() as i32,
        from.y + (f64::from(to.y - from.y) * part).round() as i32,
    )
}
