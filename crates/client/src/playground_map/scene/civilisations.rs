//! Imported art uses the same scene actor and visible-cell residency as stock art.
use super::*;
use crate::game_assets::{civilisation_animation, civilisation_art};
use aoe_assets::catalog::civilisations::{CivilisationArt, NativeAnimation};
use aoe_protocol::{
    BuildingKind, GameplayBuildingState, GameplayUnitState, NativeAction, UnitTask,
};
use aoe_rendering::{SceneUnit, SceneUnitKind};

fn native_tick(client: &Client) -> (f64, f64) {
    (
        client
            .presentation
            .live_tick(client.last_frame)
            .unwrap_or(client.village.tick as f64),
        f64::from(client.config.tick_hz.max(1)),
    )
}

#[inline(never)]
fn sprite(
    catalogue: &CivilisationArt,
    id: Option<u16>,
    (clock, looping): (f64, bool),
    heading: u16,
    mut body: SceneUnit,
    corpse: bool,
    building: bool,
) -> Option<SceneUnit> {
    let loops = looping.then_some(body.id.0);
    let (kind, frame) = sprite_frame(catalogue, id, clock, loops, heading, corpse, building)?;
    body.kind = kind;
    Some(body.with_actor_frame(frame))
}

fn sprite_frame(
    catalogue: &CivilisationArt,
    id: Option<u16>,
    clock: f64,
    // The entity whose looping clip this is; `None` plays once from `clock`.
    looping: Option<u32>,
    heading: u16,
    corpse: bool,
    building: bool,
) -> Option<(SceneUnitKind, u16)> {
    let (slot, clip) = civilisation_animation(catalogue, id?)?;
    let kind = SceneUnitKind::imported_actor(slot, corpse, building)?;
    let period = clip.duration() + f64::from(clip.replay_seconds);
    let offset = looping.map_or(0.0, |id| aoe_core::loop_offset(id.into(), period));
    let phase = clip.phase(clock + offset, looping.is_some());
    Some((kind, heading | (phase << 4)))
}

fn manager_role(kind: aoe_protocol::UnitKind) -> Option<&'static str> {
    use aoe_protocol::UnitKind as K;
    Some(match kind {
        K::Steward => "Steward",
        K::Governor => "Governor",
        K::Vassal => "Vassal",
        K::Captain => "Captain",
        K::General => "General",
        K::Admiral => "Admiral",
        K::Abbot => "Abbot",
        K::Ranger => "Ranger",
        K::Merchant => "Merchant",
        K::King => "King",
        K::Pioneer => "Pioneer",
        _ => return None,
    })
}

// The name the titles go by (civ-titles.js); empty until the match's roster has loaded.
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function manager_civilisation(player) { return window.aoeCivilisations?.nameOf(player) ?? ''; }
")]
extern "C" {
    fn manager_civilisation(player: u16) -> String;
}

/// The art of a manager in civilisation `civ`, called `name` (#1977): the DE unit its role is
/// drawn with there. `None` keeps the manager's stock pose, as when the category was imported
/// without manager art.
pub(super) fn manager_art<'a>(
    rows: &'a CivilisationArt,
    civ: u16,
    name: &str,
    kind: aoe_protocol::UnitKind,
) -> Option<&'a aoe_assets::catalog::civilisations::UnitArt> {
    rows.unit(civ, aoe_core::manager_art_unit(name, manager_role(kind)?)?)
}

type ArtKey = (aoe_core::PlayerId, aoe_protocol::UnitKind);
type Binding = (aoe_assets::catalog::civilisations::UnitArt, f64);

/// A charge contains thousands of poses but only a few combinations
/// of owner and unit kind. Bind those combinations once per draw.
pub(super) struct Bindings(Vec<Option<(ArtKey, Option<Binding>)>>);

impl Bindings {
    pub(super) fn new() -> Self {
        Self(vec![None; 512])
    }
    fn resolve(&mut self, state: &GameplayUnitState, rows: &CivilisationArt) -> Option<Binding> {
        let key = (state.player, state.kind);
        let slot = (usize::from(state.player.0) * 257 + state.kind as usize) & 511;
        if let Some((cached, binding)) = self.0[slot]
            && cached == key
        {
            return binding;
        }
        let binding = bind(state, rows);
        self.0[slot] = Some((key, binding));
        binding
    }
}

fn bind(state: &GameplayUnitState, rows: &CivilisationArt) -> Option<Binding> {
    let roster = crate::building_ui::content::native_roster()?;
    let kind = aoe_simulation::UnitKind::from_code(state.kind as u16)?;
    let (art, speed) = if let Some(unit) = roster.unit(state.player, kind) {
        let art = roster
            .player_civilisation(state.player)
            .and_then(|civ| rows.unit(civ, unit.native_id))
            .or_else(|| rows.units.iter().find(|art| art.id == unit.native_id))?;
        (
            art,
            f64::from(unit.combat.speed_hundredths.unwrap_or(0)) / 100.0,
        )
    } else {
        let civ = roster.player_civilisation(state.player)?;
        // Ask the page only for managers, not for every villager.
        manager_role(state.kind)?;
        let name = manager_civilisation(state.player.0);
        (
            manager_art(rows, civ, &name, state.kind)?,
            crate::unit_visuals::native_walk_speed(state.kind),
        )
    };
    Some((*art, speed))
}

pub(super) fn unit(
    client: &Client,
    state: &GameplayUnitState,
    travelled: f64,
    bindings: &mut Bindings,
) -> Option<(SceneUnitKind, u16, bool)> {
    let rows = civilisation_art()?;
    let (art, speed) = bindings.resolve(state, &rows)?;
    let (tick, hz) = native_tick(client);
    let moving = state.moving
        && (client
            .presentation
            .trebuchet_frame(state, client.last_frame)
            .is_some()
            || !super::actors::stalled(client, state));
    let heading = moving
        .then(|| client.presentation.native_heading(*state))
        .flatten()
        .map(u16::from)
        .unwrap_or_else(|| (20 - u16::from(state.facing % 8) * 2) % 16);
    let corpse = state.death_tick.is_some();
    let clock = client.last_frame / 1000.0;
    let (graphic, clock, looping) = if let Some(dead) = state.death_tick {
        let seconds = (tick - dead.0 as f64).max(0.0) / hz;
        let duration = art
            .death
            .and_then(|id| civilisation_animation(&rows, id).map(|(_, a)| a.duration()))
            .unwrap_or(0.0);
        if seconds < duration || art.decay.is_none() {
            (art.death, seconds, false)
        } else {
            (art.decay, seconds - duration, false)
        }
    } else if moving {
        (
            art.moving.or(art.idle),
            if speed > 0.0 { travelled / speed } else { 0.0 },
            true,
        )
    } else if state.task == UnitTask::Attacking
        && let Some(NativeAction::AttackStarted(start)) = state.native_action
    {
        (
            art.attack.or(art.idle),
            (tick - start.0 as f64).max(0.0) / hz,
            false,
        )
    } else if state.task == UnitTask::Attacking && manager_role(state.kind).is_some() {
        // A hero's swing is not an imported unit's timed native action: loop it.
        (art.attack.or(art.idle), clock, true)
    } else if matches!(
        state.task,
        UnitTask::Gathering | UnitTask::Building | UnitTask::Fishing
    ) {
        (art.working.or(art.idle), clock, true)
    } else {
        (art.idle, clock, true)
    };
    let loops = looping.then_some(state.id.0);
    let (kind, frame) = sprite_frame(&rows, graphic, clock, loops, heading, corpse, false)?;
    Some((kind, frame, moving))
}

#[inline(never)]
fn building_art(
    player: aoe_core::PlayerId,
    kind: BuildingKind,
    stock: Option<i32>,
) -> Option<(std::rc::Rc<CivilisationArt>, usize)> {
    // Standard walls use the connectivity rows in their composition.
    if kind.is_wall() {
        return None;
    }
    let roster = crate::building_ui::content::native_roster()?;
    let code = aoe_simulation::BuildingKind::from_code(kind as u8)?;
    let imported = roster.building_actor(player, code);
    let rows = civilisation_art()?;
    let index = building_binding(&rows, roster.player_civilisation(player), imported, stock)?;
    Some((rows, index))
}

fn building_binding(
    rows: &CivilisationArt,
    civilisation: Option<u16>,
    imported: Option<u16>,
    stock: Option<i32>,
) -> Option<usize> {
    let id = imported.or_else(|| u16::try_from(stock?).ok())?;
    civilisation
        .and_then(|civ| {
            rows.buildings
                .binary_search_by_key(&(civ, id), |b| (b.civ, b.id))
                .ok()
        })
        .or_else(|| imported.and_then(|id| rows.buildings.iter().position(|art| art.id == id)))
}

pub(crate) fn far_building_key(state: &GameplayBuildingState) -> i32 {
    let facing = crate::building_ui::building_facing(state.kind, 1000, state.footprint, |_| false);
    let stock = super::standing_building_kind(state).oriented_building_id(facing);
    picture_key(state.player, state.kind, stock)
}

fn picture_key(player: aoe_core::PlayerId, kind: BuildingKind, stock: Option<i32>) -> i32 {
    building_art(player, kind, stock)
        .and_then(|(catalogue, index)| catalogue.buildings[index].idle)
        .map_or_else(
            || stock.filter(|_| kind.identity().is_some()).unwrap_or(-1),
            crate::game_assets::civilisation_thumbnail_key,
        )
}

/// The far view's picture of a building nobody has built yet.
pub(crate) fn building_picture(
    player: aoe_core::PlayerId,
    kind: BuildingKind,
    age: aoe_protocol::Age,
    [side, depth]: [i32; 2],
    turned: bool,
) -> i32 {
    let [width, height] = if turned { [depth, side] } else { [side, depth] };
    let footprint = aoe_core::TileRect::from_xywh(0, 0, width, height);
    let facing = crate::building_ui::building_facing(kind, 1000, footprint, |_| false);
    let slot = crate::building_ui::age_sprite_slot(kind, 1000, false, age) as u8;
    let stock = aoe_rendering::SceneUnitKind::building(slot).oriented_building_id(facing);
    picture_key(player, kind, stock)
}

pub(super) fn rubble_millis(state: &GameplayBuildingState) -> Option<u64> {
    let (catalogue, index) = building_art(
        state.player,
        state.kind,
        super::building_kind(state).building_id(),
    )?;
    let art = &catalogue.buildings[index];
    let seconds = art
        .death
        .and_then(|id| civilisation_animation(&catalogue, id))
        .map_or(0.0, |(_, a)| a.duration());
    Some((seconds * 1_000.0).ceil() as u64)
}

pub(crate) fn preview_building(
    client: &Client,
    player: aoe_core::PlayerId,
    kind: BuildingKind,
    body: SceneUnit,
) -> Option<SceneUnit> {
    // These are rendered by the terrain and bridge rules. Their scene slots
    // can alias a stock building (for example Roads use the palisade slot).
    if matches!(
        kind,
        BuildingKind::Farm | BuildingKind::Bridge | BuildingKind::Road
    ) {
        return None;
    }
    let (catalogue, index) =
        building_art(player, kind, body.kind.oriented_building_id(body.facing))?;
    sprite(
        &catalogue,
        catalogue.buildings[index].idle,
        (client.last_frame / 1000.0, true),
        0,
        body,
        false,
        true,
    )
}

pub(super) fn append_building(
    client: &Client,
    state: &GameplayBuildingState,
    body: SceneUnit,
    destroyed: bool,
    units: &mut Vec<SceneUnit>,
) -> bool {
    let stock = if destroyed {
        super::building_kind(state)
    } else {
        body.kind
    };
    let Some((catalogue, index)) = building_art(
        state.player,
        state.kind,
        stock.oriented_building_id(body.facing),
    ) else {
        return false;
    };
    let art = &catalogue.buildings[index];
    let clip = |id| civilisation_animation(&catalogue, id);
    let mut damage = None;
    let mut flag = None;
    let front = if destroyed {
        let time = client.art.building_elapsed(state.id.0) / 1000.0;
        let death = art.death.and_then(clip).map_or(0.0, |(_, a)| a.duration());
        let collapsing = time < death;
        let (graphic, time) = if collapsing {
            (art.death, time)
        } else {
            (art.rubble.or(art.death), time - death)
        };
        // The renderer stands a collapse at its footprint and lays rubble flat.
        let mut body = body;
        body.visual.set_moving(collapsing);
        sprite(&catalogue, graphic, (time, false), 0, body, true, true)
    } else if state.progress_permille < 1000 {
        art.construction.and_then(clip).and_then(|(slot, a)| {
            let kind = SceneUnitKind::imported_actor(slot, false, true)?;
            Some(
                SceneUnit {
                    kind,
                    visual: body.visual.with_construction_foundation(),
                    ..body
                }
                .with_actor_frame(construction_frame(a, state.progress_permille)),
            )
        })
    } else {
        let clock = client.last_frame / 1000.0;
        let stage = art.damage(state.hp, state.max_hp);
        damage = stage.filter(|stage| !stage.replace).and_then(|stage| {
            sprite(
                &catalogue,
                Some(stage.graphic),
                (clock, true),
                0,
                body,
                false,
                false,
            )
        });
        if crate::playground::game::village::hud::flagged(client, state) {
            flag = sprite(
                &catalogue,
                art.garrison,
                (clock, true),
                0,
                body,
                false,
                true,
            );
        }
        let idle = if state.kind.is_gate() && state.flags.gate_open() {
            if art.open.is_none() {
                return false;
            }
            art.open
        } else {
            art.idle
        };
        let graphic = stage
            .filter(|stage| stage.replace)
            .map_or(idle, |stage| Some(stage.graphic));
        sprite(&catalogue, graphic, (clock, true), 0, body, false, true)
    };
    let Some(front) = front else { return false };
    units.push(front);
    units.extend(damage);
    units.extend(flag.map(|flag| aoe_rendering::scene_roof_flag(&client.art, front, flag)));
    true
}

fn construction_frame(clip: NativeAnimation, progress: u16) -> u16 {
    let progress = u32::from(progress.min(999));
    if clip.frames == 1 && clip.rows == 3 && clip.frame_seconds == 0.0 {
        // DE's three scaffold stages are stored as three single-frame rows.
        // The imported actor indexes each row from a sixteen-position heading.
        let row = (progress * 3 / 1000) as u16;
        (row * 16).div_ceil(3)
    } else {
        ((progress * u32::from(clip.frames) / 1000) as u16) << 4
    }
}

pub(super) fn projectile(
    catalogue: &CivilisationArt,
    id: u16,
    chemistry: bool,
) -> Option<(SceneUnitKind, NativeAnimation, f64, bool)> {
    let shot = catalogue.projectile(id)?;
    let index = shot.chemistry.filter(|_| chemistry).unwrap_or(shot.art);
    let (slot, mut art) = civilisation_animation(catalogue, index)?;
    // Burning arrows retain the plain arrow's pitch cells despite a nonzero
    // animation timer. Keep independent animations (such as fireballs) timed.
    if index != shot.art
        && let Some((_, plain)) = civilisation_animation(catalogue, shot.art)
        && plain.rows > 1
        && plain.frame_seconds == 0.0
        && (art.rows, art.frames) == (plain.rows, plain.frames)
    {
        art.frame_seconds = 0.0;
    }
    let kind = SceneUnitKind::imported_actor(slot, false, false)?;
    Some((kind, art, f64::from(shot.arc), index != shot.art))
}

pub(super) fn projectile_phase(clip: NativeAnimation, seconds: f64, slope: f64) -> u16 {
    if clip.rows > 1 && clip.frame_seconds == 0.0 {
        super::projectiles::pitch(clip.frames, slope)
    } else {
        clip.phase(seconds, true)
    }
}

#[path = "civilisations/tests.rs"]
#[cfg(test)]
mod tests;
