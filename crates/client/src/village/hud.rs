use super::{Client, building_center, owner};
use crate::playground::game::map;
pub(crate) mod header;
use aoe_protocol::{BuildingKind, ResourceKind, UnitKind, UnitTask};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(
    inline_js = "export function village_update(values, status) { window.aoeInterface?.numeric(values, status); } export function village_details(details) { window.aoeInterface?.details(details); }"
)]
extern "C" {
    fn village_update(values: &[f64], status: &str);
    fn village_details(details: &[f64]);
}

const BUILDING_OFFSET: usize = UnitKind::ALL.len();
const RELIC_KIND: usize = ANIMAL_OFFSET + aoe_protocol::AnimalKind::Wolf as usize + 1;
const ANIMAL_OFFSET: usize = BUILDING_OFFSET + BuildingKind::ALL.len();

#[wasm_bindgen(
    inline_js = "export function kingdom_activity_update(v) { window.aoeActivity?.update(v); }"
)]
extern "C" {
    fn kingdom_activity_update(values: &[f64]);
}

fn flag(value: bool) -> f64 {
    f64::from(u8::from(value))
}

/// The colour the scene renders this player with, packed as 0xRRGGBB.
fn rendered_colour(client: &Client, player: aoe_core::PlayerId, owner: aoe_core::PlayerId) -> f64 {
    let [r, g, b] = aoe_rendering::player_colour(player, owner, client.team_colour).map(u32::from);
    f64::from(r << 16 | g << 8 | b)
}

/// Whether the building shows a garrison or relic flag to this viewer.
pub(in super::super) fn flagged(
    client: &Client,
    building: &aoe_protocol::GameplayBuildingState,
) -> bool {
    flag_count(client, building, owner(client)) != 0.0
}

fn flag_count(
    client: &Client,
    building: &aoe_protocol::GameplayBuildingState,
    owner: aoe_core::PlayerId,
) -> f64 {
    let count = if building.kind == BuildingKind::Monastery {
        super::relics::stored(client, building.id).map_or(0.0, |store| f64::from(store.count))
    } else {
        building.garrison.len() as f64
    };
    if building.player == owner {
        return count;
    }
    if count == 0.0 && !building.flags.occupied() {
        return 0.0;
    }
    let footprint = building.footprint;
    let visible = (footprint.min.y..footprint.max.y)
        .any(|y| (footprint.min.x..footprint.max.x).any(|x| client.fog.state([x, y]) == 2));
    if visible { -1.0 } else { 0.0 }
}

pub(in super::super) fn update(client: &Client, css_viewport: [i32; 2]) {
    actors(client, css_viewport);
    markers(client, css_viewport);
}

pub(in super::super) fn markers(client: &Client, css_viewport: [i32; 2]) {
    let panel_scale = f64::from(css_viewport[0]) / f64::from(client.canvas.width());
    let details = super::presentation::values(client, panel_scale);
    village_details(&details);
    // Detailed markers, contacts and the counts outside the streamed region
    // must describe the same view, even on a frame that skips the unit panel.
    crate::playground::game::strategic::update(client);
}

pub(in super::super) fn actors(client: &Client, css_viewport: [i32; 2]) {
    let owner = owner(client);
    let mut fighters = super::selection::owned_units(client)
        .filter(|unit| super::orders::can_choose_stance(unit.kind));
    let stance = fighters
        .next()
        .filter(|first| fighters.all(|unit| unit.stance == first.stance))
        .map_or("", |u| ["0", "1", "2", "3"][u.stance as usize]);
    if client
        .canvas
        .get_attribute("data-selected-stance")
        .as_deref()
        != Some(stance)
    {
        let _ = client.canvas.set_attribute("data-selected-stance", stance);
    }
    let overview = crate::playground::game::strategic::active(client);
    // Header (see `header.rs`): four stockpiles, used/cap, four worker counts,
    // clock, native-art flag, actor and idle counts, upkeep rate and shortage,
    // income per minute in wood, food, gold, stone, wood upkeep, then the minutes
    // the food lasts. Each actor
    // record contains nineteen numbers. Production rows follow the actors.
    // Decode immediately in JS; never retain a view of WASM memory.
    let viewport = css_viewport.map(|size| f64::from(size.max(1)));
    let panel_scale = f64::from(css_viewport[0]) / f64::from(client.canvas.width());
    let scale = [
        viewport[0] / f64::from(client.canvas.width()),
        viewport[1] / f64::from(client.canvas.height()),
    ];
    // Keep one terrain snapshot for the entire HUD update. Empty and
    // strategic views can avoid preparing the detailed scene altogether.
    let scene = std::cell::OnceCell::new();
    let screen = |position, selected, painted: Option<f32>| {
        crate::hud_visibility::project_if_horizontal(
            client.camera,
            position,
            scale,
            viewport,
            selected,
            || {
                let height = if overview {
                    client.camera.focus_elevation_meters
                } else if let Some(height) = painted {
                    // Same contact as the sprite already drawn this frame.
                    f64::from(height)
                } else {
                    scene
                        .get_or_init(|| map::scene::prepare(client))
                        .height(position)
                        .unwrap_or_else(|| map::elevation_at_world(client, position))
                };
                let point = client.camera.world_to_screen_at_height(position, height);
                [point.x * scale[0], point.y * scale[1]]
            },
        )
    };
    let camera = aoe_rendering::SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    let heads = if overview {
        std::collections::HashMap::new()
    } else {
        // Reuse the displayed pose instead of rebuilding every world actor to
        // find the few selected health-bar anchors.
        client
            .selected
            .units
            .iter()
            .filter_map(|id| client.rendered_frame.unit(*id))
            .filter_map(|u| {
                aoe_rendering::scene_unit_bounds(
                    &client.art,
                    u,
                    camera,
                    (client.last_frame / 100.0) as usize,
                )
                .map(|bounds| {
                    (
                        u.id,
                        (bounds[1] - 5.0) * f64::from(css_viewport[1])
                            / f64::from(client.canvas.height()),
                    )
                })
            })
            .collect()
    };
    let head = |id, y| {
        heads
            .get(&id)
            .copied()
            .unwrap_or(y - 42.0 * client.camera.zoom)
    };
    let mut values = header::values(client);
    let selection: std::collections::HashSet<_> = client.selected.units.iter().copied().collect();
    let candidates = if overview {
        None
    } else {
        client.presentation.hud_candidates(client, scale[0])
    };
    let mut remaining = candidates.as_deref();
    for unit in client.units.values() {
        if unit.player == owner
            && matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            && let Some(kind) = worker_resource(unit)
        {
            values[6 + match kind {
                ResourceKind::Wood => 0,
                ResourceKind::Food => 1,
                ResourceKind::Gold => 2,
                ResourceKind::Stone => 3,
            }] += 1.0;
        }
        // The global worker count above includes everyone. Project only
        // actors whose displayed position can reach the HUD, plus selection.
        if let Some(ids) = remaining.as_mut() {
            while ids.first().is_some_and(|&id| id < unit.id) {
                *ids = &ids[1..];
            }
            if ids.first() != Some(&unit.id) {
                continue;
            }
        }
        let selected = selection.contains(&unit.id);
        // Strategic views show details for selected units only.
        if overview && !selected {
            continue;
        }
        let drawn = client.rendered_frame.unit(unit.id);
        let position = drawn.map_or_else(|| client.presentation.position(*unit), |u| u.position);
        let Some([x, y]) = screen(position, selected, drawn.map(|u| u.elevation_meters)) else {
            continue;
        };
        let top = head(unit.id, y);
        if !crate::hud_visibility::visible([x, y], top, viewport, selected) {
            continue;
        }
        values[12] += 1.0;
        // A hunter on its way to game reports food, as `selection::job_of` counts it.
        let resource = unit
            .carried
            .map(|load| load.kind)
            .or(unit.gathering)
            .or(unit.hunt_target.map(|_| aoe_protocol::ResourceKind::Food));
        // Only the selection panel reads combat stats. The marker stream
        // still carries each visible actor's health, task, load and owner.
        let [attack, melee, pierce, capacity, range] = if selected {
            let rules = crate::building_ui::content::rules();
            let player = client
                .village
                .players
                .iter()
                .find(|p| p.player == unit.player);
            let researched = player.map_or(0, |p| p.researched);
            let base = crate::unit_visuals::display_combat(unit.player, unit.kind, researched);
            let stats = aoe_simulation::apply_research_stats(
                base,
                player.is_some_and(|p| p.age >= aoe_protocol::Age::Feudal),
                researched,
            );
            if selection.len() == 1 {
                header::combat(&mut values, base.attack, stats);
            }
            let loom = researched & 1 != 0 && unit.kind == UnitKind::Villager;
            let capacity = if unit.kind == UnitKind::FishingShip {
                15
            } else {
                let capacity = rules.villager_capacity(researched)
                    + u16::from(
                        unit.task == UnitTask::Farming
                            && researched & aoe_protocol::Tech::HeavyPlow.bit() != 0,
                    );
                capacity.max(unit.carried.map_or(0, |load| load.amount))
            };
            [
                f64::from(stats.attack),
                f64::from(stats.melee_armour) + flag(loom),
                f64::from(stats.pierce_armour) + 2.0 * flag(loom),
                f64::from(capacity),
                f64::from(stats.range),
            ]
        } else {
            [0.0; 5]
        };
        values.extend_from_slice(&[
            f64::from(unit.id.0),
            if unit.kind.is_imported() { 1024.0 } else { 0.0 } + f64::from(unit.kind as u16),
            x,
            y,
            flag(selected),
            match unit.native_action {
                Some(aoe_protocol::NativeAction::TrebuchetTransform(_))
                    if unit.kind == UnitKind::Trebuchet =>
                {
                    18.0
                }
                Some(aoe_protocol::NativeAction::TrebuchetTransform(_)) => 19.0,
                _ => unit.task as u8 as f64,
            },
            if unit.kind == UnitKind::Monk && super::relics::carries(client, unit.id) {
                5.0
            } else {
                resource.map_or(4.0, |kind| kind as u8 as f64)
            },
            f64::from(unit.carried.map_or(0, |load| load.amount)),
            f64::from(unit.hp),
            f64::from(unit.max_hp),
            attack,
            melee,
            pierce,
            top,
            capacity,
            range,
            f64::from(unit.player.0),
            flag(unit.player == owner),
            rendered_colour(client, unit.player, owner),
        ]);
    }
    // The far view details the selected ones only.
    let known = client.village.buildings.as_slice();
    let chosen = overview.then(|| client.selected.buildings_in(known));
    let all = (!overview).then_some(known);
    for building in chosen
        .into_iter()
        .flatten()
        .chain(all.into_iter().flatten())
    {
        let selected = client.selected.has_building(building.id);
        let Some([x, y]) = screen(building_center(building), selected, None) else {
            continue;
        };
        if !crate::hud_visibility::visible([x, y], y - 48.0, viewport, selected) {
            continue;
        }
        values[12] += 1.0;
        values.extend_from_slice(&[
            f64::from(building.id.0),
            building_actor_code(building.kind),
            x,
            y,
            flag(selected),
            if building.production_queue.is_empty() {
                5.0
            } else {
                6.0
            },
            4.0,
            0.0,
            f64::from(building.hp),
            f64::from(building.max_hp),
            0.0,
            0.0,
            0.0,
            y,
            0.0,
            0.0,
            f64::from(building.player.0),
            flag(building.player == owner),
            rendered_colour(client, building.player, owner),
        ]);
    }
    for animal in &client.village.animals {
        let selected = client.selected.units.contains(&animal.id);
        if overview && !selected {
            continue;
        }
        let Some([x, y]) = screen(animal.position.as_tiles(), selected, None) else {
            continue;
        };
        let top = head(animal.id, y);
        if !crate::hud_visibility::visible([x, y], top, viewport, selected) {
            continue;
        }
        values[12] += 1.0;
        let (hp, attack) = match animal.kind {
            aoe_protocol::AnimalKind::Sheep => (7, 0),
            aoe_protocol::AnimalKind::Deer => (5, 0),
            aoe_protocol::AnimalKind::Boar => (75, 7),
            aoe_protocol::AnimalKind::Wolf => (25, 3),
        };
        values.extend_from_slice(&[
            f64::from(animal.id.0),
            (ANIMAL_OFFSET + animal.kind as usize) as f64,
            x,
            y,
            flag(selected),
            13.0 + animal.task as u8 as f64,
            0.0,
            f64::from(animal.food_remaining),
            f64::from(animal.hp),
            f64::from(hp),
            f64::from(attack),
            0.0,
            0.0,
            top,
            0.0,
            0.0,
            animal.owner.map_or(-1.0, |p| f64::from(p.0)),
            flag(animal.owner == Some(owner) && animal.hp > 0),
            animal
                .owner
                .map_or(0.0, |p| rendered_colour(client, p, owner)),
        ]);
    }
    for relic in super::relics::ground(client) {
        let selected = client.selected.units.contains(&relic.id);
        if overview && !selected {
            continue;
        }
        let Some([x, y]) = screen(relic.position.as_tiles(), selected, None) else {
            continue;
        };
        if !crate::hud_visibility::visible([x, y], y, viewport, selected) {
            continue;
        }
        let mut actor = [0.0; 19];
        actor[..6].copy_from_slice(&[
            f64::from(relic.id.0),
            RELIC_KIND as f64,
            x,
            y,
            flag(selected),
            13.0,
        ]);
        actor[13] = y;
        actor[16] = -1.0;
        values[12] += 1.0;
        values.extend(actor);
    }
    let group = client.selected.buildings.len() > 1;
    // Snapshots and merged building deltas already keep site IDs ordered.
    let selected = client.selected.buildings_in(&client.village.buildings);
    let producers = selected.filter(|building| {
        building.player == owner
            && if group {
                building.hp > 0
                    && (!building.production_queue.is_empty()
                        || UnitKind::ALL.iter().any(|kind| {
                            crate::building_ui::rules(building.kind).trains(*kind as u16)
                        }))
            } else {
                Some(building.id) == client.selected.building_id
            }
    });
    for building in producers {
        let queue = &building.production_queue;
        let (elapsed, total) = queue.first().map_or((0.0, 0.0), |entry| {
            (entry.progress_ticks as f64, entry.total_ticks as f64)
        });
        values.extend([
            f64::from(building.id.0),
            building.kind as u8 as f64,
            queue.len() as f64,
            elapsed,
            total,
        ]);
        let hz = f64::from(client.config.tick_hz.max(1));
        for entry in queue {
            let kind = match entry.kind {
                aoe_protocol::ProductionKind::Unit(unit) => f64::from(unit as u16),
                aoe_protocol::ProductionKind::Technology(tech) => -1.0 - f64::from(tech as u8),
            };
            values.extend([
                f64::from(entry.id as u32),
                f64::from((entry.id >> 32) as u32),
                kind,
                entry.total_ticks as f64 / hz,
            ]);
        }
    }
    village_update(&values, map::feedback::connection_label(client));
    super::relics::update(client);
    super::building_panel::update(client, panel_scale);
    let activity = crate::kingdom_activity::summarize(super::own_buildings(client, owner), owner);
    let mut rows = Vec::with_capacity(activity.len() * 5);
    for entry in activity {
        rows.extend_from_slice(&[
            flag(entry.research),
            f64::from(entry.kind),
            f64::from(entry.count),
            f64::from(entry.progress),
            f64::from(entry.building.0),
        ]);
    }
    kingdom_activity_update(&rows);
    super::steward::present(client, panel_scale);
}

/// The top bar counts every stage of a gatherer's trip, including the
/// walk to work and the wait at the depot. A hunter contributes to food.
pub(in super::super) fn worker_resource(
    unit: &aoe_protocol::GameplayUnitState,
) -> Option<ResourceKind> {
    if unit.hp == 0
        || matches!(unit.kind, UnitKind::TradeCart | UnitKind::TradeCog)
        || matches!(
            unit.task,
            UnitTask::Idle
                | UnitTask::Building
                | UnitTask::Seeding
                | UnitTask::Attacking
                | UnitTask::Dying
        )
    {
        return None;
    }
    unit.gathering
        .or(unit.hunt_target.map(|_| ResourceKind::Food))
}

fn building_actor_code(kind: aoe_protocol::BuildingKind) -> f64 {
    let offset = if kind.is_imported() {
        1280
    } else {
        BUILDING_OFFSET
    };
    (offset + kind as usize) as f64
}
