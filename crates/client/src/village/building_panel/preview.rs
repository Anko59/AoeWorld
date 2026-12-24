//! The ghosts of what a click would build, close up.
use super::*;
use aoe_core::TileCoord;

#[inline(never)]
pub(in super::super::super) fn preview(client: &Client, units: &mut Vec<aoe_rendering::SceneUnit>) {
    let mut state = Vec::new();
    let mut described = String::new();
    if client.village.compound.is_some()
        && let Some(at) = client.pointer.and_then(|p| construction::origin(client, p))
    {
        let plan = construction::compound::plan(client, at);
        let sites = plan.sites.iter().map(|&site| (site, true));
        for (index, ((kind, tile), legal)) in sites
            .chain(plan.blocked.iter().map(|&site| (site, false)))
            .enumerate()
        {
            units.push(ghost(client, kind, tile, index, legal, None));
        }
        state.extend([
            f64::from(u8::from(!plan.sites.is_empty())),
            (plan.sites.len() + plan.blocked.len()) as f64,
            plan.blocked.len() as f64,
            0.0,
        ]);
        described = construction::compound::describe(&plan);
    } else if let Some(kind) = client.village.placement
        && let Some(at) = client.pointer.and_then(|p| construction::origin(client, p))
    {
        let tiles = construction::tiles(client, at).unwrap_or_default();
        let bridge = kind == aoe_protocol::BuildingKind::Bridge;
        let count = if bridge {
            tiles.len().saturating_sub(2)
        } else {
            tiles.len()
        };
        let geometry = !bridge
            || tiles
                .first()
                .zip(tiles.last())
                .is_some_and(|(&a, &b)| aoe_core::BridgeSpan::new(a, b).is_some());
        let available = geometry && construction::enabled(client, kind, count as u32);
        let mut invalid = 0;
        for (index, t) in tiles.iter().enumerate() {
            let legal = available && construction::tile_valid(client, kind, &tiles, index);
            invalid += usize::from(!legal);
            units.push(ghost(client, kind, *t, index, legal, Some(&tiles)));
        }
        let valid = count > 0 && invalid == 0;
        state.push(f64::from(u8::from(valid)));
        let reason = if !bridge || valid {
            0
        } else if tiles.len() < 2 {
            1
        } else if !geometry {
            2
        } else if tiles.first().is_some_and(|tile| {
            map::terrain_tile(client, tile.x, tile.y)
                .is_some_and(|ground| ground.water != aoe_map::WaterKind::None)
        }) {
            3
        } else if tiles.last().is_some_and(|tile| {
            map::terrain_tile(client, tile.x, tile.y)
                .is_some_and(|ground| ground.water != aoe_map::WaterKind::None)
        }) {
            4
        } else if !available {
            5
        } else {
            6
        };
        state.extend([tiles.len() as f64, invalid as f64, f64::from(reason)]);
    }
    placement_update(&state, &described);
}

/// The building of `kind` as it would stand at `tile`, one of a `line` of
/// walls, road or bridge pieces or on its own.
fn ghost(
    client: &Client,
    kind: BuildingKind,
    tile: TileCoord,
    index: usize,
    legal: bool,
    line: Option<&[TileCoord]>,
) -> aoe_rendering::SceneUnit {
    let footprint = building_ui::rules(kind);
    let player = owner(client);
    let age = client
        .village
        .players
        .iter()
        .find(|p| p.player == player)
        .map_or(aoe_protocol::Age::Dark, |p| p.age);
    let position = [
        f64::from(tile.x) + f64::from(footprint.side) / 2.0,
        f64::from(tile.y) + f64::from(footprint.depth) / 2.0,
    ];
    let line = line.unwrap_or_default();
    let body = aoe_rendering::SceneUnit {
        kind: if kind == BuildingKind::Bridge {
            building_ui::bridge_piece(line, index)
        } else {
            aoe_rendering::SceneUnitKind::building(building_ui::age_sprite_slot(
                kind, 1000, false, age,
            ) as u8)
        },
        id: aoe_core::EntityId((1 << 31) + index as u32),
        position,
        visual: aoe_rendering::SceneUnitVisual::new(false)
            .with_player(Some(player), player, client.team_colour, false)
            .with_ghost(legal),
        facing: if kind.is_wall() {
            building_ui::wall_frame(tile, |p| {
                index.checked_sub(1).and_then(|i| line.get(i)) == Some(&p)
                    || line.get(index + 1) == Some(&p)
            })
        } else {
            0
        },
        elevation_meters: map::elevation_at_world(client, position) as f32,
    };
    map::scene::preview_building(client, player, kind, body).unwrap_or(body)
}
