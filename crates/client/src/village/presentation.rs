//! Bounded HUD extras: authoritative resource selection and strategic markers.
use super::{Client, building_center, owner};
use crate::playground::game::map;
use crate::resource_state::ResourceStateCache;
use aoe_core::{ScreenPoint, TileCoord};
use aoe_protocol::UnitKind;

#[path = "presentation/forces.rs"]
mod forces;
pub(in super::super) use forces::*;

pub(in super::super) fn values(client: &Client, scale: f64) -> Vec<f64> {
    super::rally::present(client);
    let owner = owner(client);
    let mut palette = [None; 256];
    let buildings = if minimap_wants_buildings() {
        client.village.buildings.as_slice()
    } else {
        &[]
    };
    let mut values = Vec::with_capacity(9 + 5 * (client.units.len() + buildings.len()));
    values.resize(9, 0.0);
    values[0] = f64::from(u8::from(
        client
            .socket
            .as_ref()
            .is_some_and(|s| s.ready_state() == web_sys::WebSocket::OPEN),
    ));
    // Header: connection, selected kind/remaining, cursor (6-9: gather fish,
    // forage, chop, mine), highlight center,
    // actor count, resource count, highlight width. Actor records append owner and RGB to world triples.
    values[1] = -1.0;
    for u in client.units.values() {
        let position = u.position.as_tiles();
        if u.hp > 0
            && (u.player == owner || client.fog.state(position.map(|p| p.floor() as i32)) == 2)
        {
            values[6] += 1.0;
            // Low bits mark buildings, economy, ships and local ownership.
            // Above them the actor carries its actual unit kind.
            // The far view calls two armies a fight only when blows are traded.
            let target = u.attack_target.and_then(|id| {
                client
                    .units
                    .get(&id)
                    .map(|t| (t.player, t.position.as_tiles()))
                    .or_else(|| {
                        client
                            .presentation
                            .building(&client.village.buildings, id)
                            .map(|b| (b.player, building_center(b)))
                    })
            });
            let blows = crate::strategic::trading_blows(
                u.task == aoe_protocol::UnitTask::Attacking,
                u.player,
                position,
                target,
            );
            actor_marker(
                client,
                &mut palette,
                &mut values,
                f64::from(
                    ((u.kind as u16 + 1) << 4)
                        | (u16::from(u.player == owner) << 3)
                        | (u16::from(u.kind.is_naval()) << 2)
                        | (u16::from(u.kind.is_civilian()) << 1),
                ) + if blows {
                    crate::strategic::TRADING_BLOWS
                } else {
                    0.0
                },
                position,
                u.player,
                owner,
            );
        }
    }
    for b in buildings {
        values[6] += 1.0;
        // The building bit, with the same local ownership bit as a unit's.
        let kind = if b.player == owner { 9.0 } else { 1.0 };
        actor_marker(
            client,
            &mut palette,
            &mut values,
            kind,
            building_center(b),
            b.player,
            owner,
        );
    }

    // Strategic actors update at HUD cadence. Never build a detailed picking
    // scene for a distant overview.
    let charted = resources_charted();
    if crate::playground::game::strategic::active(client) {
        // The overview draws live resource markers from the same bounded set
        // of resident chunks as the detailed view. Starting nodes go first,
        // and a node that also appears in a chunk is sent once.
        let mut sent = std::collections::HashSet::new();
        let natural = client
            .terrain_chunks
            .values()
            .flat_map(|chunk| chunk.resources().map(|(node, _)| *node));
        for node in client.resources.starting_nodes().chain(natural) {
            if !needs_marker(&node, charted)
                || client.fog.state([node.tile.x, node.tile.y]) == 0
                || !client.resources.visible(node.id)
                || !sent.insert(node.id)
            {
                continue;
            }
            values[7] += 1.0;
            resource_marker(&mut values, node);
        }
        return values;
    }
    let focus = client.selected.units.iter().find_map(|id| {
        client
            .units
            .get(id)
            .filter(|u| {
                u.player == owner && matches!(u.kind, UnitKind::Villager | UnitKind::FishingShip)
            })
            .map(|u| u.position.as_tiles())
    });
    let villager = focus.is_some();
    let pointer = client
        .pointer
        .map(|point| super::picking::Hover::cursor(client, point));
    let hover = if villager
        && !client.village.move_cursor
        && client.village.placement.is_none()
        && client.drag.is_none()
    {
        pointer.as_ref().and_then(|p| p.resource())
    } else {
        None
    };
    let mut targets: [Option<([f64; 2], f64)>; 4] = [None; 4];
    let camera_chunk = [
        (client.camera.center[0] as i32).div_euclid(aoe_map::CHUNK_TILES),
        (client.camera.center[1] as i32).div_euclid(aoe_map::CHUNK_TILES),
    ];
    let owned_selection = super::selection::owned_units(client).next().is_some();
    values[3] = if owned_selection {
        if hover.is_some() {
            1.0
        } else if client.pointer.is_some_and(|p| passable(client, p)) {
            2.0
        } else {
            3.0
        }
    } else {
        0.0
    };
    if !client.village.move_cursor
        && client.village.placement.is_none()
        && client.drag.is_none()
        && owned_selection
        && let Some(point) = client.pointer
        && let Some(cursor) = &pointer
    {
        let actor = cursor.actor();
        if client.village.garrison_cursor {
            values[3] = super::garrison::target(client, point)
                .map_or(3.0, |building| super::garrison::hover(client, building));
        } else if let Some(cursor) = super::navy::hover(client, actor) {
            values[3] = cursor;
        } else if actor.is_some_and(|(id, _, _)| super::relics::pickup_monk(client, id).is_some()) {
            values[3] = 13.0;
        } else if actor.is_some_and(|a| a.1) {
            values[3] = if !super::construction::villagers(client).is_empty() {
                5.0
            } else {
                4.0
            };
        } else if actor.is_some_and(|a| a.2)
            || (actor.is_none() && hover.is_none() && cursor.enemy_building().is_some())
        {
            values[3] = 4.0;
        } else if actor.is_none()
            && hover.is_none()
            && let Some(building) = super::garrison::target(client, point)
        {
            values[3] = super::garrison::hover(client, building);
        } else if actor.is_none()
            && hover.is_none()
            && !super::construction::builders(client).is_empty()
            && super::construction::target(client, point).is_some_and(|b| {
                b.construction == aoe_protocol::ConstructionState::UnderConstruction
                    || b.hp < b.max_hp
            })
        {
            values[3] = 10.0;
        }
    }
    // Starting-kit nodes live in the resource overlay, not in terrain chunks.
    let starting: Vec<_> = client.resources.starting_nodes().collect();
    // A pan can leave hundreds of decoded forest chunks far from the
    // camera. Keep the entire height envelope, including the zero-height
    // fallback, and the worker hint area. An explicitly picked resource
    // can still report its stock after we move away.
    let extent = map::terrain_visible_tiles(client);
    let zero = client
        .camera
        .visible_tiles_at_height(client.config, 8.0, 0.0);
    let side = aoe_map::CHUNK_TILES;
    let lo = [extent.min.x.min(zero.min.x), extent.min.y.min(zero.min.y)];
    let hi = [extent.max.x.max(zero.max.x), extent.max.y.max(zero.max.y)];
    let all_nodes = client.selected.resource_id.is_some() || hover.is_some();
    let natural = client
        .terrain_chunks
        .values()
        .filter(|chunk| {
            let (x, y) = chunk.coordinate();
            all_nodes
                || (villager
                    && x.abs_diff(camera_chunk[0]) <= 1
                    && y.abs_diff(camera_chunk[1]) <= 1)
                || (x * side < hi[0]
                    && (x + 1) * side > lo[0]
                    && y * side < hi[1]
                    && (y + 1) * side > lo[1])
        })
        .flat_map(|chunk| chunk.resources().map(|(node, _)| node));
    if let Some((kind, remaining)) = client
        .selected
        .resource_id
        .and_then(|id| starting_selection(id, &client.resources))
    {
        // Starting nodes leave the overlay list at zero; the selection stays.
        values[1] = kind;
        values[2] = remaining;
    }
    let ground = std::cell::OnceCell::new();
    for node in natural.chain(starting.iter()) {
        if client.fog.state([node.tile.x, node.tile.y]) == 0 {
            continue;
        }
        if client.selected.resource_id == Some(node.id) {
            values[1] = resource_selection_kind(node.object, node.kind);
            values[2] = f64::from(client.resources.remaining(node.id, node.initial_amount));
        }
        if !client.resources.visible(node.id) {
            continue;
        }
        let world = [f64::from(node.tile.x) + 0.5, f64::from(node.tile.y) + 0.5];
        let chunk = (
            node.tile.x.div_euclid(aoe_map::CHUNK_TILES),
            node.tile.y.div_euclid(aoe_map::CHUNK_TILES),
        );
        if let Some(focus) = focus
            && chunk.0.abs_diff(camera_chunk[0]) <= 1
            && chunk.1.abs_diff(camera_chunk[1]) <= 1
        {
            let distance = (world[0] - focus[0]).powi(2) + (world[1] - focus[1]).powi(2);
            let slot = &mut targets[node.kind as usize];
            if slot.is_none_or(|(_, old)| distance < old) {
                *slot = Some((world, distance));
            }
        }
        let highlighted = hover.is_some_and(|(id, _)| id == node.id);
        if highlighted && values[3] == 1.0 {
            values[3] = gather_cursor(node.object, node.kind);
        }
        let Some((p, visible)) =
            crate::hud_visibility::resource_projection(client.camera, world, highlighted, || {
                let height = ground
                    .get_or_init(|| map::scene::prepare(client))
                    .height(world)
                    .unwrap_or_else(|| map::elevation_at_world(client, world));
                client.camera.world_to_screen_at_height(world, height)
            })
        else {
            continue;
        };
        if highlighted {
            values[4] = p.x * scale;
            values[5] = p.y * scale;
            values[8] = (aoe_core::ISO_TILE_WIDTH * client.camera.zoom * scale).max(10.0);
        }
        if visible && needs_marker(node, charted) {
            values[7] += 1.0;
            resource_marker(&mut values, *node);
        }
    }
    for (kind, target) in targets.into_iter().enumerate() {
        if let Some((world, distance)) = target {
            let p = map::screen_position(client, world);
            values.extend_from_slice(&[kind as f64, p.x * scale, p.y * scale, distance]);
        }
    }
    client.village.hovered_resource.set(
        hover
            .filter(|_| (6.0..=9.0).contains(&values[3]))
            .map(|(id, _)| id),
    );
    values
}

/// The gather cursor names the work, as AoE2's do: a fishing hook over fish
/// (never a builder's hammer), a basket over berries, an axe over trees and a
/// pick over gold and stone.
pub(in super::super) fn gather_cursor(
    object: aoe_map::ObjectKind,
    kind: aoe_map::ResourceKind,
) -> f64 {
    match (object, kind) {
        (aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish, _) => 6.0,
        (_, aoe_map::ResourceKind::Food) => 7.0,
        (_, aoe_map::ResourceKind::Wood) => 8.0,
        _ => 9.0,
    }
}

/// HUD tags distinguish food objects without changing their stockpile kind.
pub(super) fn resource_selection_kind(
    object: aoe_map::ObjectKind,
    kind: aoe_map::ResourceKind,
) -> f64 {
    match object {
        aoe_map::ObjectKind::ShoreFish => 4.0,
        aoe_map::ObjectKind::DeepFish => 5.0,
        _ => kind as u8 as f64,
    }
}

/// Kind and authoritative remaining amount of a selected starting-kit resource,
/// including one at zero that the overlay list no longer yields.
pub(super) fn starting_selection(id: u64, resources: &ResourceStateCache) -> Option<(f64, f64)> {
    let node = aoe_map::ResourceNode::starting_from_id(id)?;
    Some((
        f64::from(node.kind as u8),
        f64::from(resources.remaining(id, node.initial_amount)),
    ))
}

fn passable(client: &Client, point: ScreenPoint) -> bool {
    let Some(p) = map::world_at_screen(client, point) else {
        return false;
    };
    let tile = TileCoord::new(p[0].floor() as i32, p[1].floor() as i32);
    let occupant = client
        .village
        .buildings
        .iter()
        .find(|b| b.contains_tile(tile));
    let bridge = occupant.is_some_and(|b| {
        b.kind == aoe_protocol::BuildingKind::Bridge
            && b.construction == aoe_protocol::ConstructionState::Complete
    });
    if !bridge
        && client.map_content_hash.is_some()
        && aoe_rendering::surface_hit_at(&map::scene::prepare(client).triangles, point)
            .is_none_or(|hit| !hit.1)
    {
        return false;
    }
    let terrain = map::terrain_tile(client, tile.x, tile.y);
    // Orders are accepted independently per unit: a mixed selection can move
    // wherever at least one living owned unit's domain permits it.
    let ground = client.selected.units.iter().any(|id| {
        client.units.get(id).is_some_and(|u| {
            u.player == owner(client)
                && u.hp > 0
                && if u.kind.is_naval() {
                    !bridge && terrain.is_some_and(|t| t.water != aoe_map::WaterKind::None)
                } else {
                    bridge || terrain.map_or(client.map_content_hash.is_none(), |t| t.passable)
                }
        })
    });
    let resource = map::feedback::blocker_at(client, tile).is_some_and(|object| {
        !matches!(
            object,
            aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish
        )
    });
    let building = occupant.is_some_and(|b| {
        !matches!(
            b.kind,
            aoe_protocol::BuildingKind::Farm | aoe_protocol::BuildingKind::Road
        )
    }) && !bridge;
    aoe_simulation::destination_passable(ground, resource, building)
}

#[inline(never)]
fn marker(values: &mut Vec<f64>, kind: f64, position: [f64; 2]) {
    values.extend_from_slice(&[kind, position[0], position[1]]);
}

/// The minimap draws every kind except wood. Once the map chart supplies
/// natural trees, only match-placed trees still need a discovery record.
/// Depletion travels separately, including for trees on the chart.
pub(super) fn needs_marker(node: &aoe_map::ResourceNode, charted: bool) -> bool {
    !charted || node.kind != aoe_map::ResourceKind::Wood || node.id & (1 << 37) != 0
}

pub(super) fn resource_marker(values: &mut Vec<f64>, node: aoe_map::ResourceNode) {
    marker(
        values,
        resource_selection_kind(node.object, node.kind),
        [f64::from(node.tile.x) + 0.5, f64::from(node.tile.y) + 0.5],
    );
    // Preserve the u64 identity as two exact u32 limbs across the HUD boundary.
    values.extend_from_slice(&[f64::from(node.id as u32), f64::from((node.id >> 32) as u32)]);
}

fn actor_marker(
    client: &Client,
    palette: &mut [Option<(aoe_core::PlayerId, f64)>; 256],
    values: &mut Vec<f64>,
    kind: f64,
    position: [f64; 2],
    player: aoe_core::PlayerId,
    owner: aoe_core::PlayerId,
) {
    marker(values, kind, position);
    let entry = &mut palette[usize::from(player.0) & 255];
    let colour = if let Some((id, colour)) = *entry
        && id == player
    {
        colour
    } else {
        let [r, g, b] = super::diplomacy::map_colour(client, player, owner).map(u32::from);
        let colour = f64::from(r << 16 | g << 8 | b);
        *entry = Some((player, colour));
        colour
    };
    values.extend_from_slice(&[f64::from(player.0), colour]);
}

#[wasm_bindgen::prelude::wasm_bindgen(
    inline_js = "export function resources_charted() { return window.aoeNavigation?.strategic?.charted?.() ?? false; }
export function minimap_update(values) { window.aoeNavigation?.minimap?.(values); }
export function minimap_wants_buildings() { return window.aoeNavigation?.wantsBuildings?.() ?? true; }"
)]
extern "C" {
    fn resources_charted() -> bool;
    /// Whether the minimap is zoomed in far enough to mark each building from
    /// the actor stream. Nothing else reads them there.
    fn minimap_wants_buildings() -> bool;
    fn minimap_update(values: &[f64]);
}

/// Only the minimap uses these coarse cells.
pub(in super::super) fn minimap(
    client: &Client,
    units: Vec<(u16, aoe_core::PlayerId, u32)>,
    buildings: Vec<(u16, aoe_core::PlayerId, u32)>,
) {
    let viewer = owner(client);
    let mut palette = [None; 256];
    let size = [client.config.width_tiles, client.config.height_tiles];
    let mut values = Vec::with_capacity((units.len() + buildings.len()) * 6);
    for (building, layer) in [(0, units), (1, buildings)] {
        for (cell, player, count) in layer {
            let kind = building | (u8::from(player == viewer) << 3);
            let position = crate::strategic::minimap_position(cell, size);
            actor_marker(
                client,
                &mut palette,
                &mut values,
                f64::from(kind),
                position,
                player,
                viewer,
            );
            values.push(f64::from(count));
        }
    }
    minimap_update(&values);
}
