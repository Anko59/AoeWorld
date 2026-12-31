#[path = "picking/bodies.rs"]
mod bodies;
#[path = "picking/gatherer.rs"]
mod gatherer;
#[path = "picking/near.rs"]
mod near;
#[path = "picking/select.rs"]
mod select;

use super::{Client, mine, owner};
use crate::playground::game::{map, position_at};
use aoe_core::{EntityId, ScreenPoint};
use aoe_protocol::ResourceKind;
use aoe_rendering::SceneCamera;

/// One immutable view of one pointer. The cursor may need all four
/// answers, but the latest set of poses needs to be gathered only once.
pub(super) struct Hover<'a> {
    client: &'a Client,
    point: ScreenPoint,
    bodies: std::cell::OnceCell<bodies::Bodies<'a>>,
    nearby: std::cell::OnceCell<Option<near::Target>>,
    actor: std::cell::OnceCell<Option<(EntityId, bool, bool)>>,
    building: std::cell::OnceCell<Option<(f64, EntityId)>>,
    resource: std::cell::OnceCell<Option<(f64, u64, ResourceKind)>>,
}

impl<'a> Hover<'a> {
    pub(super) fn new(client: &'a Client, point: ScreenPoint) -> Self {
        Self {
            client,
            point,
            bodies: Default::default(),
            nearby: Default::default(),
            actor: Default::default(),
            building: Default::default(),
            resource: Default::default(),
        }
    }

    pub(super) fn cursor(client: &'a Client, point: ScreenPoint) -> Self {
        let cursor = Self::new(client, point);
        let _ = cursor.bodies.set(bodies::Bodies::displayed(client));
        cursor
    }

    fn bodies(&self) -> &bodies::Bodies<'a> {
        self.bodies.get_or_init(|| bodies::Bodies::new(self.client))
    }

    pub(super) fn actor(&self) -> Option<(EntityId, bool, bool)> {
        self.exact_actor().or_else(|| self.nearby()?.actor())
    }

    fn nearby(&self) -> Option<near::Target> {
        *self.nearby.get_or_init(|| near::find(self))
    }

    fn exact_actor(&self) -> Option<(EntityId, bool, bool)> {
        *self.actor.get_or_init(|| target_at(self, false))
    }

    fn building(&self) -> Option<(f64, EntityId)> {
        *self.building.get_or_init(|| building_at(self))
    }

    fn exact_resource(&self) -> Option<(f64, u64, ResourceKind)> {
        *self.resource.get_or_init(|| resource_at(self))
    }

    pub(super) fn resource(&self) -> Option<(u64, ResourceKind)> {
        self.exact_resource()
            .map(|(_, id, kind)| (id, kind))
            .or_else(|| match self.nearby()? {
                near::Target::Tree(id) => Some((id, ResourceKind::Wood)),
                _ => None,
            })
    }

    pub(super) fn enemy_building(&self) -> Option<EntityId> {
        if self.actor().is_some() || self.resource().is_some() {
            return None;
        }
        let (_, id) = self.building()?;
        let b = self
            .client
            .presentation
            .building(&self.client.village.buildings, id)?;
        super::diplomacy::attackable(self.client, b.player).then_some(id)
    }
}

/// Shared pointer target for orders and cursor feedback, units before scenery.
pub(in super::super) fn actor(
    client: &Client,
    point: ScreenPoint,
) -> Option<(EntityId, bool, bool)> {
    Hover::new(client, point).actor()
}

pub(in super::super) fn unit(client: &Client, point: ScreenPoint) -> Option<EntityId> {
    let hover = Hover::new(client, point);
    target_at(&hover, true)
        .map(|(id, _, _)| id)
        .or_else(|| match hover.nearby()? {
            near::Target::Unit(id, _) => Some(id),
            _ => None,
        })
}

fn target_at(hover: &Hover<'_>, units_only: bool) -> Option<(EntityId, bool, bool)> {
    let (client, point) = (hover.client, hover.point);
    if crate::playground::game::strategic::active(client) {
        return crate::playground::game::strategic::unit(client, point).map(|id| {
            (
                id,
                false,
                super::diplomacy::attackable(client, client.units[&id].player),
            )
        });
    }
    let bodies = hover.bodies();
    let camera = bodies.camera;
    let scene = &bodies.scene;
    let terrain_depth = aoe_rendering::surface_depth_at(&scene.triangles, point);
    let units = bodies
        .candidates()
        .iter()
        .filter_map(|id| client.units.get(id))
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
            let (unit, parts) = bodies.for_id(id).next()?;
            let depth = aoe_rendering::scene_unit_depth(&client.art, unit);
            let foot =
                camera.world_to_screen_at_height(unit.position, f64::from(unit.elevation_meters));
            (terrain_depth.is_none_or(|surface| surface <= depth + 1e-6)
                && if let Some(body) = parts.first().filter(|body| body.contains(point)) {
                    body.hit(point)
                } else {
                    crate::unit_visuals::actor_hit_projected(
                        parts.first().map(|body| body.bounds).or_else(|| {
                            aoe_rendering::scene_unit_bounds(
                                &client.art,
                                unit,
                                bodies.projection(),
                                client.last_frame as usize,
                            )
                        }),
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

#[cfg(test)]
pub(in super::super) fn enemy_building(client: &Client, point: ScreenPoint) -> Option<EntityId> {
    Hover::new(client, point).enemy_building()
}

pub(in super::super) fn click(
    client: &mut Client,
    point: ScreenPoint,
    unit: Option<EntityId>,
    add: bool,
) {
    select::click(client, point, unit, add);
}

pub(super) fn building_target(client: &Client, point: ScreenPoint) -> Option<(f64, EntityId)> {
    Hover::new(client, point).building()
}

/// The building painted under the pointer. For what is drawn with the scene
/// itself: this never gathers a scene, which would ask the same again.
pub(super) fn painted_building(client: &Client, point: ScreenPoint) -> Option<EntityId> {
    if !client.rendered_frame.has_frame() {
        return None;
    }
    Hover::cursor(client, point).building().map(|(_, id)| id)
}

fn building_at(hover: &Hover<'_>) -> Option<(f64, EntityId)> {
    let (client, point) = (hover.client, hover.point);
    if crate::playground::game::strategic::active(client) {
        return None;
    }
    let bodies = hover.bodies();
    let camera = bodies.camera;
    let scene = &bodies.scene;
    let terrain_depth = aoe_rendering::surface_depth_at(&scene.triangles, point);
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
    let sites = &client.village.buildings;
    bodies
        .candidates()
        .iter()
        .filter_map(|&id| client.presentation.building(sites, id))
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
            bodies
                .for_id(b.id)
                .map(move |(unit, parts)| (unit, parts, ground))
        })
        .filter_map(|(u, parts, ground)| {
            let depth = if ground {
                world.map_or(0.0, |p| {
                    p[0] + p[1] + 2.0 * scene.height(p).unwrap_or(f64::from(u.elevation_meters))
                })
            } else {
                aoe_rendering::scene_unit_depth(&client.art, u)
            };
            (terrain_depth.is_none_or(|surface| surface <= depth + 1e-6)
                && (ground
                    || if parts.is_empty() {
                        aoe_rendering::scene_building_hit(
                            &client.art,
                            u,
                            bodies.projection(),
                            client.last_frame as usize,
                            point,
                        )
                    } else {
                        parts.iter().any(|part| part.building_hit(u, point))
                    }))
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
    // A watcher owns none of that kind: the clicked one stays selected.
    if client.watching.spectator {
        return;
    }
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
        .filter(|u| u.task != aoe_protocol::UnitTask::Deserting)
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
    client.selected.same_kind(candidates, mine(client), kind);
}

pub(in super::super) fn double_building(client: &mut Client) {
    let Some(building) = client.village.buildings.iter().find(|b| {
        Some(b.id) == client.selected.building_id && b.player == mine(client) && b.hp > 0
    }) else {
        return;
    };
    let (kind, primary) = (building.kind, building.id);
    let scale = client.camera.viewport[1] / f64::from(client.canvas.client_height().max(1));
    let top = bar_bottom(client, scale);
    let bottom = client.camera.viewport[1] - 208.0 * scale;
    let mut visible = std::collections::BTreeSet::new();
    visible.extend(
        client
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
            }),
    );
    let candidates = client
        .village
        .buildings
        .iter()
        .map(|b| (b.id, b.player, b.kind, b.hp > 0 && visible.contains(&b.id)))
        .collect::<Vec<_>>();
    client
        .selected
        .same_buildings(candidates, mine(client), kind, primary);
}

/// The resource under the pointer, unless a nearer cliff face hides it. The
/// same frontmost-surface test as `passable` keeps gather feedback and orders
/// from reaching a resource behind an occluding cliff.
#[inline(never)]
pub(in super::super) fn resource(
    client: &Client,
    point: ScreenPoint,
) -> Option<(u64, ResourceKind)> {
    Hover::new(client, point).resource()
}

#[path = "picking/resources.rs"]
mod resources;
use resources::resource_at;
