#[path = "picking/gatherer.rs"]
mod gatherer;
#[path = "picking/select.rs"]
mod select;

use super::{Client, owner};
use crate::playground::game::{map, position_at};
use aoe_core::{EntityId, ScreenPoint};
use aoe_protocol::ResourceKind;
use aoe_rendering::SceneCamera;

/// Shared pointer target for orders and cursor feedback, units before scenery.
pub(in super::super) fn actor(
    client: &Client,
    point: ScreenPoint,
) -> Option<(EntityId, bool, bool)> {
    target(client, point, false)
}

pub(in super::super) fn unit(client: &Client, point: ScreenPoint) -> Option<EntityId> {
    target(client, point, true).map(|(id, _, _)| id)
}

fn target(client: &Client, point: ScreenPoint, units_only: bool) -> Option<(EntityId, bool, bool)> {
    if crate::playground::game::strategic::active(client) {
        return crate::playground::game::strategic::unit(client, point).map(|id| {
            (
                id,
                false,
                super::diplomacy::attackable(client, client.units[&id].player),
            )
        });
    }
    let (camera, scene) = client.rendered_frame.view()?;
    let terrain_depth = aoe_rendering::surface_depth_at(&scene.triangles, point);
    let rendered = client.rendered_frame.painted_units();
    let units = client
        .units
        .values()
        .filter(|u| u.hp > 0)
        .map(|u| (u.id, false, super::diplomacy::attackable(client, u.player)));
    let animals = client
        .village
        .animals
        .iter()
        .filter(|_| !units_only)
        .filter(|a| a.hp > 0 || a.food_remaining > 0)
        .map(|a| (a.id, true, false));
    // A remembered animal is drawn at its last-seen pose on explored fog, so
    // it stays clickable (huntable) there even though it is not live.
    let remembered = client
        .village
        .animal_sightings
        .hidden(&client.fog, &client.village.animals)
        .filter(|_| !units_only)
        .map(|a| (a.id, true, false));
    let relics = super::relics::ground(client)
        .iter()
        .filter(|_| !units_only)
        .map(|r| (r.id, true, false));
    units
        .chain(animals)
        .chain(remembered)
        .chain(relics)
        .filter_map(|(id, animal, enemy)| {
            let start = rendered.partition_point(|u| u.id < id);
            let (index, unit) = rendered
                .iter()
                .enumerate()
                .skip(start)
                .take_while(|(_, u)| u.id == id)
                .find(|(i, _)| !client.rendered_frame.parts(*i).is_empty())?;
            let body = client.rendered_frame.parts(index).first()?;
            let depth = aoe_rendering::scene_unit_depth(&client.art, *unit);
            let foot =
                camera.world_to_screen_at_height(unit.position, f64::from(unit.elevation_meters));
            (terrain_depth.is_none_or(|surface| surface <= depth + 1e-6)
                && if body.contains(point) {
                    body.hit(point)
                } else {
                    crate::unit_visuals::actor_hit_projected(
                        Some(body.bounds),
                        foot.x,
                        [point.x, point.y],
                        camera.zoom,
                        || [foot.x, foot.y],
                    )
                })
            .then_some((depth, id, animal, enemy))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, id, a, e)| (id, a, e))
}

pub(in super::super) fn enemy_building(client: &Client, point: ScreenPoint) -> Option<EntityId> {
    if actor(client, point).is_some() || resource_target(client, point).is_some() {
        return None;
    }
    let (_, id) = building_target(client, point)?;
    client
        .village
        .buildings
        .iter()
        .find(|b| b.id == id && super::diplomacy::attackable(client, b.player))
        .map(|b| b.id)
}

pub(in super::super) fn click(
    client: &mut Client,
    point: ScreenPoint,
    unit: Option<EntityId>,
    add: bool,
) {
    select::click(client, point, unit, add);
}

fn building_target(client: &Client, point: ScreenPoint) -> Option<(f64, EntityId)> {
    if crate::playground::game::strategic::active(client) {
        return None;
    }
    // A skipped pan leaves both the terrain and actors under the old camera.
    let current;
    let (camera, scene) = match client.rendered_frame.view() {
        Some(view) => view,
        None => {
            current = map::scene::prepare(client);
            (client.camera, current.as_ref())
        }
    };
    let terrain_depth = aoe_rendering::surface_depth_at(&scene.triangles, point);
    let rendered = client.rendered_frame.painted_units();
    let world = if client.map_content_hash.is_none() {
        Some(camera.screen_to_world_at_height(point, 0.0))
    } else {
        aoe_rendering::pick_surface_point(&scene.triangles, point)
    };
    let road = world.and_then(|p| {
        let tile = aoe_core::TileCoord::new(p[0].floor() as i32, p[1].floor() as i32);
        client
            .village
            .buildings
            .iter()
            .find(|b| {
                b.hp > 0 && b.kind == aoe_protocol::BuildingKind::Road && b.contains_tile(tile)
            })
            .map(|b| (p[0] + p[1] + 2.0 * scene.height(p).unwrap_or(0.0), b.id))
    });
    client
        .village
        .buildings
        .iter()
        .filter(|b| b.hp > 0)
        .flat_map(|b| {
            // Farms and Fish Traps use the Farm art. Pick their footprint even
            // where its crop or water sprite has no opaque pixels.
            let ground = matches!(
                b.kind,
                aoe_protocol::BuildingKind::Farm | aoe_protocol::BuildingKind::FishTrap
            ) && world.is_some_and(|p| {
                p[0] >= f64::from(b.footprint.min.x)
                    && p[0] < f64::from(b.footprint.max.x)
                    && p[1] >= f64::from(b.footprint.min.y)
                    && p[1] < f64::from(b.footprint.max.y)
            });
            let start = rendered.partition_point(|u| u.id < b.id);
            rendered[start..]
                .iter()
                .copied()
                .take_while(move |u| u.id == b.id)
                .enumerate()
                .map(move |(offset, u)| (start + offset, u, ground))
        })
        .filter_map(|(index, u, ground)| {
            let depth = if ground {
                world.map_or(0.0, |p| {
                    p[0] + p[1] + 2.0 * scene.height(p).unwrap_or(f64::from(u.elevation_meters))
                })
            } else {
                aoe_rendering::scene_unit_depth(&client.art, u)
            };
            (terrain_depth.is_none_or(|surface| surface <= depth + 1e-6)
                && (ground
                    || client
                        .rendered_frame
                        .parts(index)
                        .iter()
                        .any(|part| part.building_hit(u, point))))
            .then_some((depth, u.id))
        })
        .chain(road)
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
}

fn bar_bottom(client: &Client, scale: f64) -> f64 {
    client
        .document
        .get_element_by_id("top-bar")
        .map_or(0.0, |bar| bar.get_bounding_client_rect().bottom() * scale)
}

pub(in super::super) fn double_click(client: &mut Client, unit: EntityId) {
    let Some(kind) = client.units.get(&unit).map(|u| u.kind) else {
        return;
    };
    // The HTML frame uses CSS pixels; projection uses the capped canvas backing.
    let scale = client.camera.viewport[1] / f64::from(client.canvas.client_height().max(1));
    let top = bar_bottom(client, scale);
    let bottom = client.camera.viewport[1] - 208.0 * scale;
    let candidates = client
        .units
        .values()
        .map(|u| {
            let p = map::screen_position(client, position_at(client, u.id));
            (
                u.id,
                u.player,
                u.kind,
                p.x >= 0.0 && p.y >= top && p.x < client.camera.viewport[0] && p.y < bottom,
            )
        })
        .collect::<Vec<_>>();
    client.selected.same_kind(candidates, owner(client), kind);
}

pub(in super::super) fn double_building(client: &mut Client) {
    let Some(building) = client.village.buildings.iter().find(|b| {
        Some(b.id) == client.selected.building_id && b.player == owner(client) && b.hp > 0
    }) else {
        return;
    };
    let (kind, primary) = (building.kind, building.id);
    let scale = client.camera.viewport[1] / f64::from(client.canvas.client_height().max(1));
    let top = bar_bottom(client, scale);
    let bottom = client.camera.viewport[1] - 208.0 * scale;
    let visible = client
        .rendered_frame
        .painted_units()
        .iter()
        .enumerate()
        .filter_map(|(index, unit)| {
            let parts = client.rendered_frame.parts(index);
            let intersects = |[left, y, right, base]: [f64; 4]| {
                right >= 0.0 && base >= top && left < client.camera.viewport[0] && y < bottom
            };
            let visible = if parts.is_empty() {
                let (camera, _) = client.rendered_frame.view()?;
                let p = camera
                    .world_to_screen_at_height(unit.position, f64::from(unit.elevation_meters));
                intersects([p.x, p.y, p.x, p.y])
            } else {
                parts.iter().any(|part| intersects(part.bounds))
            };
            visible.then_some(unit.id)
        })
        .collect::<std::collections::BTreeSet<_>>();
    let candidates = client
        .village
        .buildings
        .iter()
        .map(|b| (b.id, b.player, b.kind, b.hp > 0 && visible.contains(&b.id)))
        .collect::<Vec<_>>();
    client
        .selected
        .same_buildings(candidates, owner(client), kind, primary);
}

/// The resource under the pointer, unless a nearer cliff face hides it. The
/// same frontmost-surface test as `passable` keeps gather feedback and orders
/// from reaching a resource behind an occluding cliff.
#[inline(never)]
pub(in super::super) fn resource(
    client: &Client,
    point: ScreenPoint,
) -> Option<(u64, ResourceKind)> {
    let (_, id, kind) = resource_target(client, point)?;
    Some((id, kind))
}

fn resource_target(client: &Client, point: ScreenPoint) -> Option<(f64, u64, ResourceKind)> {
    if crate::playground::game::strategic::active(client) {
        return None;
    }
    let (id, kind, world) = resource_unchecked(client, point)?;
    let scene = map::scene::prepare(client);
    let height = scene
        .height(world)
        .unwrap_or_else(|| map::elevation_at_world(client, world));
    let depth = world[0] + world[1] + height * 2.0 + 1.5;
    // Intent first: scenery must not swallow a click meant for the unit or
    // building behind it (left click, orders and the hover cursor alike).
    let gatherer = gatherer::selected(client);
    // A gatherer works beside friendly units; attack and hunt targets win.
    let actor =
        target(client, point, false).is_some_and(|(_, animal, enemy)| !gatherer || animal || enemy);
    if crate::unit_visuals::resource_hidden(
        gatherer,
        actor,
        building_target(client, point).map(|(depth, _)| depth),
        depth,
    ) {
        return None;
    }
    if client.map_content_hash.is_some()
        && aoe_rendering::cliff_face_in_front(
            &scene.triangles,
            point,
            world[0] + world[1] + 2.0 * height,
        )
    {
        return None;
    }
    Some((depth, id, kind))
}

fn resource_unchecked(
    client: &Client,
    point: ScreenPoint,
) -> Option<(u64, ResourceKind, [f64; 2])> {
    let camera = SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    let world = map::world_at_screen(client, point);
    let starting: Vec<_> = client.resources.starting_nodes().collect();
    // The rendered body rectangle: a tree's crown must target the tree.
    let scene = map::scene::prepare(client);
    let displayed = client.rendered_frame.picking_resources(&scene);
    // A drawn tree is hit through its hull only, its ground tile counting just
    // while no sprite bounds exist for it yet. Ore and food piles are low and
    // small, so their whole tile stays targetable.
    let is_tree = |kind: u8| kind == 1 || kind == aoe_rendering::SceneResource::CHOPPED_TREE;
    let resources: Vec<_> = match displayed {
        Some(shown) => shown.collect(),
        None => map::scene_resources(client),
    };
    // Whether the pointer is on the drawn body; none while it has no bounds.
    let animation = client
        .rendered_frame
        .picking_animation(&scene)
        .unwrap_or(client.last_frame as usize);
    let hull = |r: &aoe_rendering::SceneResource| {
        let (bounds, opaque) =
            aoe_rendering::scene_resource_pick(&client.art, *r, camera, animation, point)?;
        let foot = client
            .camera
            .world_to_screen_at_height(r.position, r.elevation_meters);
        Some(
            crate::unit_visuals::resource_hull_hit(bounds, [foot.x, foot.y], [point.x, point.y])
                && opaque,
        )
    };
    let outside_hull = |id: u64| {
        resources
            .iter()
            .find(|r| r.id == id && is_tree(r.kind))
            .and_then(hull)
            == Some(false)
    };
    if let Some(point) = world {
        let tile = aoe_core::TileCoord::new(point[0].floor() as i32, point[1].floor() as i32);
        if let Some(node) = client
            .terrain_chunks
            .values()
            .flat_map(|chunk| chunk.resources().map(|(node, _)| node))
            .chain(starting.iter())
            .find(|node| {
                node.tile == tile
                    && !outside_hull(node.id)
                    && client.resources.visible(node.id)
                    && client.fog.state([tile.x, tile.y]) > 0
            })
        {
            let kind = match node.kind as u8 {
                0 => ResourceKind::Food,
                1 => ResourceKind::Wood,
                2 => ResourceKind::Gold,
                _ => ResourceKind::Stone,
            };
            return Some((
                node.id,
                kind,
                [f64::from(node.tile.x) + 0.5, f64::from(node.tile.y) + 0.5],
            ));
        }
    }
    resources
        .iter()
        .copied()
        .filter(|r| r.kind <= aoe_rendering::SceneResource::CHOPPED_TREE)
        .filter_map(|r| {
            let hit = hull(&r);
            let body = hit == Some(true);
            let tile = world.is_some_and(|p| {
                p[0].floor() == r.position[0].floor() && p[1].floor() == r.position[1].floor()
            });
            // Live state wins over old pixels, including starting nodes absent
            // from a replacement snapshot (unknown natural nodes default full).
            // A tree's ground tile only stands in for a sprite that has no bounds yet.
            let current = (body || (tile && (hit.is_none() || !is_tree(r.kind))))
                && client.resources.visible(r.id)
                && client.fog.state(r.position.map(|v| v.floor() as i32)) > 0
                && (aoe_map::ResourceNode::starting_from_id(r.id).is_none()
                    || starting.binary_search_by_key(&r.id, |node| node.id).is_ok());
            current.then_some((
                r.position[0] + r.position[1] + r.elevation_meters * 2.0,
                r.id,
                r.kind,
                r.position,
            ))
        })
        .max_by(|a, b| {
            let non_tree = |kind| kind != 1 && kind != aoe_rendering::SceneResource::CHOPPED_TREE;
            non_tree(a.2)
                .cmp(&non_tree(b.2))
                .then_with(|| a.0.total_cmp(&b.0))
                .then(a.1.cmp(&b.1))
        })
        .map(|(_, id, kind, position)| {
            (
                id,
                match kind {
                    0 => ResourceKind::Food,
                    1 | aoe_rendering::SceneResource::CHOPPED_TREE => ResourceKind::Wood,
                    2 => ResourceKind::Gold,
                    _ => ResourceKind::Stone,
                },
                position,
            )
        })
}
