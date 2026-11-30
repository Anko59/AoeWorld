//! Imported art uses the same scene actor and visible-cell residency as stock art.
use super::*;
use crate::game_assets::{civilisation_animation, civilisation_art};
use aoe_assets::catalog::civilisations::{CivilisationArt, NativeAnimation};
use aoe_protocol::{GameplayBuildingState, GameplayUnitState, NativeAction, UnitTask};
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

fn sprite(
    catalogue: &CivilisationArt,
    id: Option<u16>,
    (clock, looping): (f64, bool),
    heading: u16,
    mut body: SceneUnit,
    corpse: bool,
    building: bool,
) -> Option<SceneUnit> {
    let (slot, clip) = civilisation_animation(catalogue, id?)?;
    body.kind = SceneUnitKind::imported_actor(slot, corpse, building)?;
    Some(body.with_actor_frame(heading | (clip.phase(clock, looping) << 4)))
}

pub(super) fn unit(
    client: &Client,
    state: &GameplayUnitState,
    travelled: f64,
    body: SceneUnit,
) -> Option<SceneUnit> {
    if !state.kind.is_imported() {
        return None;
    }
    let roster = crate::building_ui::content::native_roster()?;
    let rows = civilisation_art()?;
    let kind = aoe_simulation::UnitKind::from_code(state.kind as u8)?;
    let unit = roster.unit(state.player, kind)?;
    let art = roster
        .player_civilisation(state.player)
        .and_then(|civ| rows.unit(civ, unit.native_id))
        .or_else(|| rows.units.iter().find(|art| art.id == unit.native_id))?;
    let (tick, hz) = native_tick(client);
    let heading = client
        .presentation
        .native_heading(*state)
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
    } else if state.moving {
        let speed = f64::from(unit.combat.speed_hundredths.unwrap_or(0)) / 100.0;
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
    } else if matches!(
        state.task,
        UnitTask::Gathering | UnitTask::Building | UnitTask::Fishing
    ) {
        (art.working.or(art.idle), clock, true)
    } else {
        (art.idle, clock, true)
    };
    sprite(
        &rows,
        graphic,
        (clock, looping),
        heading,
        body,
        corpse,
        false,
    )
}

fn building_art(state: &GameplayBuildingState) -> Option<(std::rc::Rc<CivilisationArt>, usize)> {
    if !state.kind.is_imported() {
        return None;
    }
    let roster = crate::building_ui::content::native_roster()?;
    let rows = civilisation_art()?;
    let kind = aoe_simulation::BuildingKind::from_code(state.kind as u8)?;
    let native = roster.building(state.player, kind)?;
    let index = roster
        .player_civilisation(state.player)
        .and_then(|civ| {
            rows.buildings
                .binary_search_by_key(&(civ, native.native_id), |b| (b.civ, b.id))
                .ok()
        })
        .or_else(|| {
            rows.buildings
                .iter()
                .position(|art| art.id == native.native_id)
        })?;
    Some((rows, index))
}

pub(super) fn rubble_millis(state: &GameplayBuildingState) -> Option<u64> {
    let (catalogue, index) = building_art(state)?;
    let art = &catalogue.buildings[index];
    let seconds = art
        .death
        .and_then(|id| civilisation_animation(&catalogue, id))
        .map_or(0.0, |(_, a)| a.duration());
    Some((seconds * 1_000.0).ceil() as u64)
}

pub(super) fn append_building(
    client: &Client,
    state: &GameplayBuildingState,
    body: SceneUnit,
    destroyed: bool,
    units: &mut Vec<SceneUnit>,
) -> bool {
    let Some((catalogue, index)) = building_art(state) else {
        return false;
    };
    let art = &catalogue.buildings[index];
    let clip = |id| civilisation_animation(&catalogue, id);
    let mut damage = None;
    let front = if destroyed {
        let time = client
            .art
            .building_clocks
            .iter()
            .find_map(|&(id, time)| (id == state.id.0).then_some(time))
            .unwrap_or(0.0)
            / 1000.0;
        let death = art.death.and_then(clip).map_or(0.0, |(_, a)| a.duration());
        if time < death {
            sprite(&catalogue, art.death, (time, false), 0, body, true, true)
        } else {
            sprite(
                &catalogue,
                art.rubble.or(art.death),
                (time - death, false),
                0,
                body,
                true,
                true,
            )
        }
    } else if state.progress_permille < 1000 {
        let phase = |clip: NativeAnimation| {
            (u32::from(state.progress_permille) * u32::from(clip.frames) / 1000) as u16
        };
        art.construction.and_then(clip).and_then(|(slot, a)| {
            let kind = SceneUnitKind::imported_actor(slot, false, true)?;
            Some(SceneUnit { kind, ..body }.with_actor_frame(phase(a) << 4))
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
        let graphic = stage
            .filter(|stage| stage.replace)
            .map_or(art.idle, |stage| Some(stage.graphic));
        sprite(&catalogue, graphic, (clock, true), 0, body, false, true)
    };
    let Some(front) = front else { return false };
    units.push(front);
    if let Some(damage) = damage {
        units.push(damage);
    }
    true
}

pub(super) fn projectile(id: u16, travelled_seconds: f64) -> Option<(SceneUnitKind, u16, f64)> {
    let catalogue = civilisation_art()?;
    let shot = catalogue.projectile(id)?;
    let (slot, art) = civilisation_animation(&catalogue, shot.art)?;
    let kind = SceneUnitKind::imported_actor(slot, false, false)?;
    Some((
        kind,
        art.phase(travelled_seconds, true),
        f64::from(shot.arc),
    ))
}
