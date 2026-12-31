//! Viewport actor preparation; authoritative world storage remains complete.
use super::super::bands;
use super::*;
use aoe_rendering::SceneUnit;

fn visible_height(
    client: &Client,
    scene: &PreparedScene,
    position: [f64; 2],
    building: bool,
    pose: Option<[f64; 2]>,
) -> Option<f32> {
    let contact = || {
        scene
            .height(position)
            .unwrap_or_else(|| elevation_at_world(client, position)) as f32
    };
    match scene.actor_extents {
        None => Some(contact()),
        Some(extents) => crate::scene_culling::visible_height(
            client.camera,
            position,
            pose.unwrap_or(extents[usize::from(building)]),
            contact,
        ),
    }
}

#[cfg(test)]
pub(in super::super::super) fn units(
    client: &Client,
    scene: &PreparedScene,
) -> Vec<aoe_rendering::SceneUnit> {
    gather(client, scene, None).0
}

/// Share the ownership, fog and animation pass with the leading edge. Only
/// the first list may reach rendering and picking. Offscreen art hints
/// need no terrain query or durable state.
pub(in super::super::super) fn gather(
    client: &Client,
    scene: &PreparedScene,
    lead: Option<[f64; 2]>,
) -> (Vec<SceneUnit>, Vec<SceneUnit>) {
    let focus = client.camera.focus_elevation_meters;
    let entering = |position| {
        let Some(center) = lead else {
            return false;
        };
        let [w, h] = client.camera.viewport;
        if center == client.camera.center {
            let p = client.camera.world_to_screen_at_height(position, focus);
            return (-0.5 * w..=1.5 * w).contains(&p.x)
                && (-0.5 * h..=1.5 * h).contains(&p.y)
                && (!(0.0..=w).contains(&p.x) || !(0.0..=h).contains(&p.y));
        }
        let inside = |camera: aoe_core::Camera| {
            let p = camera.world_to_screen_at_height(position, focus);
            (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y)
        };
        inside(aoe_core::Camera {
            center,
            ..client.camera
        }) && !inside(client.camera)
    };
    let contact =
        |position, building, pose| match visible_height(client, scene, position, building, pose) {
            Some(height) => Some((height, false)),
            None if entering(position) => Some((focus as f32, true)),
            None => None,
        };
    // Bound the sprite before selecting its animation. Mesh contacts
    // interpolate the vertices of either projected or source triangles.
    // Outside the mesh the client samples resident tiles or uses zero.
    // Include a full level for triangle edge tolerance and f32 rounding.
    let camera = client.camera;
    let [bottom, top] = scene.ground_range;
    let (lo, hi) = client.terrain_resident_height_bounds.unwrap_or((0, 0));
    let low = bottom.min(f64::from(lo)) - 1.0;
    let high = top.max(f64::from(hi)) + 1.0;
    let shift = |height| {
        camera.world_to_screen_at_height(camera.center, height).y - camera.viewport[1] * 0.5
    };
    let (down, up) = (shift(low), shift(high));
    let bounded = scene.actor_extents.is_some()
        && (client.terrain_chunks.is_empty() || client.terrain_resident_height_bounds.is_some())
        && camera.zoom.is_finite()
        && camera.zoom > 0.0
        && camera.viewport.iter().all(|v| v.is_finite() && *v > 0.0);
    let mut ahead = Vec::new();
    // The viewer's units show through fog; `player` is who rings and colours call own.
    let viewer = super::super::super::village::owner(client);
    let player = super::super::super::village::mine(client);
    // Selection order matters to commands. Borrow an ordered selection
    // directly and sort a temporary copy only for out-of-order clicks.
    let mut selected = std::borrow::Cow::Borrowed(client.selected.units.as_slice());
    if !selected.is_sorted() {
        selected.to_mut().sort_unstable();
    }
    // The authoritative unit map visits IDs in order, even after culling.
    // Animals and relics below are separate streams and can revisit low IDs.
    let mut remaining = selected.as_ref();
    let mut bindings = civilisations::Bindings::new();
    let candidates = scene
        .actor_extents
        .and_then(|extent| bands::screen(camera, lead, extent[0], bounded.then_some((down, up))))
        .and_then(|window| client.presentation.candidates(client.units.len(), window));
    let nearby = candidates
        .as_ref()
        .into_iter()
        .flatten()
        .filter_map(|id| client.units.get(id));
    let all = candidates
        .is_none()
        .then(|| client.units.values())
        .into_iter()
        .flatten();
    let mut units = nearby
        .chain(all)
        .filter(|u| {
            u.player == viewer
                || client
                    .fog
                    .state([u.position.tile_floor().x, u.position.tile_floor().y])
                    == 2
        })
        .flat_map(|unit| {
            let (position, travelled) = client.presentation.sample_pose(unit);
            let point = camera.world_to_screen_at_height(position, focus);
            let outside = |[w, h]: [f64; 2]| {
                let x = w * camera.zoom + 1.0;
                let y = h * camera.zoom + 1.0;
                bounded
                    && (point.x < -x
                        || point.x > camera.viewport[0] + x
                        || point.y + down < -y
                        || point.y + up > camera.viewport[1] + y)
                    && !entering(position)
            };
            if scene
                .actor_extents
                .is_some_and(|extents| outside(extents[0]))
            {
                return [None, None];
            }
            while remaining.first().is_some_and(|&id| id < unit.id) {
                remaining = &remaining[1..];
            }
            let body = |kind, moving| aoe_rendering::SceneUnit {
                kind,
                id: unit.id,
                position,
                visual: aoe_rendering::SceneUnitVisual::new(
                    moving || position != unit.position.as_tiles(),
                )
                .with_player(Some(unit.player), player, client.team_colour, unit.hp > 0)
                .with_selected(unit.hp > 0 && remaining.first() == Some(&unit.id)),
                facing: 0,
                elevation_meters: 0.0,
            };
            // Imported art chooses its own motion, action and decay rows.
            // Only a missing native clip needs a stock pose and target lookup.
            let mut pair = if let Some((kind, frame, moving)) =
                civilisations::unit(client, unit, travelled, &mut bindings)
            {
                [Some(body(kind, moving).with_actor_frame(frame)), None]
            } else {
                let (shown, pose) = actors::shown_pose(client, unit);
                let unit = &shown;
                let kind = aoe_rendering::SceneUnitKind::actor(pose as u16);
                let body = body(kind, unit.moving)
                    .with_actor_frame(actors::animation_frame(client, unit, pose, travelled));
                // DAT unit 440 has a detonation effect and no corpse unit.
                let has_body =
                    unit.kind != aoe_protocol::UnitKind::Petard || unit.death_tick.is_none();
                [
                    has_body.then_some(body),
                    actors::death_effect(client, unit, body),
                ]
            };
            // The broad candidate window must include even the largest
            // animation. Now the slot is known, reject on its own complete
            // row before paying for elevation and downstream preparation.
            // Multipart effects and unusually small zoom use the broad bound.
            let pose = match (&pair, &client.scene_actor_extents) {
                ([Some(body), None], Some((_, rows))) if client.camera.zoom >= 0.25 => {
                    body.kind.actor_slot().and_then(|i| rows.get(i)).copied()
                }
                _ => None,
            };
            if pose.is_some_and(outside) {
                return [None, None];
            }
            let Some((height, hint)) = contact(position, false, pose) else {
                return [None, None];
            };
            for body in pair.iter_mut().flatten() {
                body.elevation_meters = height;
            }
            if hint {
                ahead.extend(pair.into_iter().flatten());
                [None, None]
            } else {
                pair
            }
        })
        .flatten()
        .collect::<Vec<_>>();
    let animals = &client.village.animals;
    let remembered = client.village.animal_sightings.hidden(&client.fog, animals);
    for (animal, live) in animals
        .iter()
        .copied()
        .map(|a| (a, true))
        .chain(remembered.map(|a| (a, false)))
    {
        let position = animal.position.as_tiles();
        let Some((height, hint)) = contact(position, false, None) else {
            continue;
        };
        let base_pose = crate::unit_visuals::animal_pose(&animal);
        let pose = crate::unit_visuals::lifecycle_pose(
            base_pose,
            animal.death_tick,
            client.village.tick.max(client.village.wildlife_tick),
            client.config.tick_hz,
        );
        let live_tick = client
            .presentation
            .live_tick(client.last_frame)
            .unwrap_or(client.village.tick as f64)
            .max(client.village.wildlife_tick as f64);
        // The fall plays once. The native decay sheet's first frame rests on
        // the ground; the following frames sink. Hold it while food remains.
        let animation_tick = if pose != base_pose && animal.food_remaining > 0 {
            animal.death_tick.map_or(live_tick, |died| died.0 as f64)
        } else {
            live_tick
        };
        let frame = crate::unit_visuals::packed_frame(
            pose,
            animal.facing,
            crate::unit_visuals::staggered(pose, animal.id, client.last_frame),
            animal.death_tick,
            animation_tick,
            client.config.tick_hz,
        );
        let unit = aoe_rendering::SceneUnit {
            kind: aoe_rendering::SceneUnitKind::actor(pose as u16),
            id: animal.id,
            position,
            visual: aoe_rendering::SceneUnitVisual::new(animal.moving)
                .with_player(animal.owner, player, client.team_colour, animal.hp > 0)
                .with_selected(live && selected.binary_search(&animal.id).is_ok() && animal.hp > 0),
            facing: 0,
            elevation_meters: height,
        }
        .with_actor_frame(frame);
        if hint {
            ahead.push(unit);
        } else {
            units.push(unit);
        }
    }
    let ground = crate::playground::game::village::relics::ground(client);
    let remembered = client.village.relic_sightings.hidden(&client.fog, ground);
    for (relic, live) in ground
        .iter()
        .copied()
        .map(|r| (r, true))
        .chain(remembered.map(|r| (r, false)))
    {
        let position = relic.position.as_tiles();
        let Some((height, hint)) = contact(position, false, None) else {
            continue;
        };
        let target = if hint { &mut ahead } else { &mut units };
        target.push(aoe_rendering::SceneUnit {
            kind: aoe_rendering::SceneUnitKind::actor(crate::unit_visuals::Pose::RelicStand as u16),
            id: relic.id,
            position,
            visual: aoe_rendering::SceneUnitVisual::new(false)
                .with_selected(live && selected.binary_search(&relic.id).is_ok()),
            facing: 0,
            elevation_meters: height,
        });
    }
    let buildings = &client.village.buildings;
    let sites = client
        .presentation
        .sites
        .get_or_init(|| bands::Sites::build(buildings));
    let walls = &sites.walls;
    let local = scene
        .actor_extents
        .and_then(|extent| bands::window(client.camera, lead, extent[1]))
        .map(|window| sites.candidates(window));
    let nearby = local.as_ref().into_iter().flatten().map(|&i| &buildings[i]);
    let all = local
        .is_none()
        .then(|| buildings.iter())
        .into_iter()
        .flatten();
    for building in nearby.chain(all) {
        if building.kind == aoe_protocol::BuildingKind::Road {
            continue;
        }
        if building.kind == aoe_protocol::BuildingKind::Bridge {
            bridges::append(client, scene, building, &mut units);
            continue;
        }
        let position = super::super::super::village::building_center(building);
        let Some((height, hint)) = contact(position, true, None) else {
            continue;
        };
        if hint && building.kind.is_gate() {
            continue;
        }
        let units = if hint { &mut ahead } else { &mut units };
        let kind = crate::building_ui::gate_kind(
            building.kind,
            building.flags.gate_open(),
            building.progress_permille,
        )
        .unwrap_or_else(|| building_kind(building));
        let facing = crate::building_ui::building_facing(
            building.kind,
            building.progress_permille,
            building.footprint,
            |t| walls.contains(&(t.x, t.y, building.kind as u8)),
        );
        let stage = client
            .art
            .compositions
            .iter()
            .find(|b| Some(b.unit_id) == kind.oriented_building_id(facing))
            .map(|art| art.damage_stage(building.hp, building.max_hp))
            .unwrap_or(0);
        let unit = aoe_rendering::SceneUnit {
            kind,
            id: building.id,
            position,
            visual: aoe_rendering::SceneUnitVisual::new(false)
                .with_player(Some(building.player), player, client.team_colour, false)
                .with_selected(client.selected.has_building(building.id))
                .with_building_size(building_size(building))
                .with_damage_stage(stage),
            facing,
            elevation_meters: height,
        };
        let first = units.len();
        let native = civilisations::append_building(client, building, unit, false, units);
        if building.kind.is_gate() {
            if !aoe_rendering::scene_building_visible(
                &client.art,
                units.get(first).copied().unwrap_or(unit),
                SceneCamera {
                    center: client.camera.center,
                    zoom: client.camera.zoom,
                    viewport: client.camera.viewport,
                    focus_elevation_meters: client.camera.focus_elevation_meters,
                },
                0,
            ) {
                units.truncate(first);
                continue;
            }
            client.village.gate_art.borrow_mut().observe(
                building.id,
                building.flags.gate_open(),
                building.progress_permille,
                true,
            );
        }
        if !native {
            units.push(unit);
        }
    }
    if lead.is_some() {
        // Conservative bounds also retain origins just outside the picture.
        ahead.extend(units.iter().filter(|u| entering(u.position)).copied());
    }
    for (building, life) in &client.village.rubble {
        if life.end <= client.village.tick || building.kind == aoe_protocol::BuildingKind::Bridge {
            continue;
        }
        let position = super::super::super::village::building_center(building);
        let Some(height) = visible_height(client, scene, position, true, None) else {
            continue;
        };
        let unit = aoe_rendering::SceneUnit {
            kind: aoe_rendering::SceneUnitKind::building(crate::building_ui::age_sprite_slot(
                building.kind,
                1000,
                false,
                building.age,
            ) as u8),
            id: building.id,
            position,
            visual: aoe_rendering::SceneUnitVisual::new(true)
                .with_player(Some(building.player), player, client.team_colour, false)
                .with_building_size(building_size(building)),
            facing: crate::building_ui::building_facing(
                building.kind,
                1000,
                building.footprint,
                |t| walls.contains(&(t.x, t.y, building.kind as u8)),
            ),
            elevation_meters: height,
        };
        if !civilisations::append_building(client, building, unit, true, &mut units) {
            units.push(unit);
        }
    }
    order(&mut units);
    projectiles::append(client, scene, &mut units);
    super::super::super::village::construction::preview::show(client, &mut units);
    (units, ahead)
}

/// Equal-ID art layers retain their submission order. Scene identities are
/// integers, so unsorted large scenes use four stable byte passes.
#[inline(never)]
pub(super) fn order(units: &mut [aoe_rendering::SceneUnit]) {
    if units.windows(2).all(|pair| pair[0].id <= pair[1].id) {
        return;
    }
    if units.len() < 24 {
        for index in 1..units.len() {
            let unit = units[index];
            let mut slot = index;
            while slot > 0 && units[slot - 1].id > unit.id {
                units[slot] = units[slot - 1];
                slot -= 1;
            }
            units[slot] = unit;
        }
        return;
    }
    let mut scratch = units.to_vec();
    let mut in_scratch = false;
    for shift in [0, 8, 16, 24] {
        let (source, target) = if in_scratch {
            (&scratch[..], &mut units[..])
        } else {
            (&units[..], &mut scratch[..])
        };
        let bucket = |unit: &aoe_rendering::SceneUnit| ((unit.id.0 >> shift) & 255) as usize;
        let mut offsets = [0; 256];
        for unit in source {
            offsets[bucket(unit)] += 1;
        }
        if offsets[bucket(&source[0])] == source.len() {
            continue;
        }
        let mut start = 0;
        for offset in &mut offsets {
            let count = *offset;
            *offset = start;
            start += count;
        }
        for unit in source {
            let offset = &mut offsets[bucket(unit)];
            target[*offset] = *unit;
            *offset += 1;
        }
        in_scratch = !in_scratch;
    }
    if in_scratch {
        units.copy_from_slice(&scratch);
    }
}
