//! A player who holds Shift over an own Town Center or Mill with a Farm armed
//! gets the best free place beside it, by the rule the Stewards use.
use super::*;

/// The Town Center or Mill the pointer asks to lay a farm beside.
fn depot(client: &Client, point: ScreenPoint) -> Option<TileRect> {
    let armed = client.village.placement == Some(BuildingKind::Farm);
    if !armed || !client.village.shift || client.village.compound.is_some() {
        return None;
    }
    let own = |b: &&aoe_protocol::GameplayBuildingState| {
        b.player == owner(client)
            && b.hp > 0
            && matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Mill)
    };
    let buildings = &client.village.buildings;
    let ground = origin(client, point);
    let on_ground = ground.and_then(|at| {
        let mut here = buildings.iter().filter(own);
        here.find(|b| b.footprint.contains(at))
    });
    // Its walls and roof stand before the ground behind it.
    let found = on_ground.or_else(|| {
        let id = super::super::picking::painted_building(client, point)?;
        buildings.iter().filter(own).find(|b| b.id == id)
    });
    found.map(|b| b.footprint)
}

fn size() -> [i32; 2] {
    let farm = building_ui::footprint(BuildingKind::Farm, TileCoord::new(0, 0), false);
    [farm.width(), farm.height()]
}

/// All ground a farm beside `depot` may take.
fn reach(depot: TileRect) -> TileRect {
    let ([width, depth], corners) = (size(), aoe_core::field_corners(depot, size()));
    // The regular ring of a wide depot starts further out than its gaps.
    TileRect::new(
        TileCoord::new(corners.min.x - width, corners.min.y - depth),
        TileCoord::new(corners.max.x + width, corners.max.y + depth),
    )
}

/// The best free place beside `depot`. Farms just ordered count as standing.
fn free(client: &Client, depot: TileRect) -> Option<TileCoord> {
    let near = standing(client, reach(depot));
    let ordered = &client.village.fields_ordered;
    let place = |at: TileCoord| footprint(client, BuildingKind::Farm, at);
    aoe_core::field_places(depot, size())
        .into_iter()
        .find(|&at| {
            let farm = place(at);
            !ordered.iter().any(|&other| meets(farm, place(other)))
                && fits(client, BuildingKind::Farm, farm, &near)
        })
}

/// What a farm beside a depot finds there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Beside {
    Free,
    Full,
    /// Nothing free, but part of the ground is not loaded or not explored.
    Unknown,
}

fn unknown(client: &Client, depot: TileRect) -> bool {
    let ground = reach(depot);
    client.map_content_hash.is_some()
        && (ground.min.y.max(0)..ground.max.y.min(client.config.height_tiles)).any(|y| {
            (ground.min.x.max(0)..ground.max.x.min(client.config.width_tiles))
                .any(|x| map::terrain_tile(client, x, y).is_none())
        })
}

/// Where the armed building goes for one pointer.
pub(super) struct Aim {
    pub at: TileCoord,
    /// Set when it asks for a farm beside a depot.
    pub beside: Option<Beside>,
}

/// Under the pointer, or beside the depot it asks for. Without a free place the
/// farm stays on the depot, in red.
pub(super) fn aim(client: &Client, point: ScreenPoint) -> Option<Aim> {
    if let Some(depot) = depot(client, point) {
        let place = free(client, depot);
        return Some(Aim {
            at: place.unwrap_or(depot.min),
            beside: Some(match place {
                Some(_) => Beside::Free,
                None if unknown(client, depot) => Beside::Unknown,
                None => Beside::Full,
            }),
        });
    }
    let at = origin(client, point)?;
    Some(Aim { at, beside: None })
}

/// The ground to load before a farm beside the depot can be judged from afar.
pub(super) fn ground(client: &Client) -> Option<TileRect> {
    depot(client, client.pointer?).map(reach)
}

/// A farm was ordered at `at`: until the server shows it, the next one goes elsewhere.
pub(super) fn ordered(client: &mut Client, kind: BuildingKind, at: TileCoord) {
    if kind == BuildingKind::Farm {
        client.village.fields_ordered.push(at);
    }
}
