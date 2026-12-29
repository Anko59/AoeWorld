//! Resource hits against the rendered ground and the nearest cliff.
use super::*;

pub(super) fn resource_at(hover: &Hover<'_>) -> Option<(f64, u64, ResourceKind)> {
    let (client, point) = (hover.client, hover.point);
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
    let actor = hover
        .exact_actor()
        .is_some_and(|(_, animal, enemy)| !gatherer || animal || enemy);
    if crate::unit_visuals::resource_hidden(
        gatherer,
        actor,
        hover.building().map(|(depth, _)| depth),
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
