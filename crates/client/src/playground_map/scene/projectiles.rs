use super::*;
use crate::unit_visuals::Pose;
use aoe_assets::catalog::civilisations::{CivilisationArt, NativeAnimation};
use aoe_protocol::{ProjectileKind, ProjectileState};
use aoe_rendering::{SceneUnit, SceneUnitKind};
#[path = "projectiles/particles.rs"]
mod particles;

/// Metres of arc height per tile of flight, capped, as drawn below.
const ARC_PER_DISTANCE: f64 = 0.25;
const ARC_LIMIT_METERS: f64 = 8.0;

/// Untimed cells run from steep ascent to steep descent. A level
/// trajectory picks the centre even for an even number of cells.
pub(super) fn pitch(frames: u16, slope: f64) -> u16 {
    let last = f64::from(frames.saturating_sub(1));
    ((0.5 - slope.atan() / std::f64::consts::PI) * last).round() as u16
}

/// Return elevation and the tangent of the same curve. Keep short shots
/// and downhill shots above the surface even for negative DAT arcs.
fn flight(start: f64, end: f64, distance: f64, arc: f64, t: f64) -> (f64, f64) {
    let peak = (distance * arc.abs()).min(ARC_LIMIT_METERS);
    let delta = end - start;
    let height = start + t * (delta + 4.0 * (1.0 - t) * peak);
    let slope = if distance > 0.0 {
        (delta + 4.0 * (1.0 - 2.0 * t) * peak) / distance
    } else {
        0.0
    };
    (height, slope)
}

/// Move only the visual origin. Never advance past a point-blank target.
fn muzzle(from: [f64; 2], to: [f64; 2], offset: [f32; 3]) -> [f64; 2] {
    let [across, forward, _] = offset.map(f64::from);
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let distance = (dx * dx + dy * dy).sqrt();
    if distance <= forward.max(0.0) {
        return from;
    }
    [
        from[0] + (dx * forward - dy * across) / distance,
        from[1] + (dy * forward + dx * across) / distance,
    ]
}

/// The packed sprite cell along the flight `from -> to`: the direction of
/// its ground path as drawn on the isometric screen.
pub(super) fn flight_facing(from: [f64; 2], to: [f64; 2]) -> u8 {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    // The sprite directions are drawn for a 2:1 projection, so a tile step
    // (dx, dy) reads (dx - dy, dx + dy) in unsquished screen axes.
    aoe_assets::catalog::units::projectile_facing(dx - dy, dx + dy)
}

fn native_heading(from: [f64; 2], to: [f64; 2]) -> u16 {
    // The DE cells step by 22.5° before isometric projection. These are the
    // tangents of the midpoints between their first-quadrant screen angles
    // (0°, 11.7°, 26.6°, 50.4°, 90°). Use the nearest projected sprite.
    const BOUNDARIES: [f64; 4] = [0.102466, 0.346926, 0.794379, 2.774623];
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let east = (dx - dy) * aoe_core::ISO_TILE_WIDTH;
    let south = (dx + dy) * aoe_core::ISO_TILE_HEIGHT;
    let row = BOUNDARIES.partition_point(|slope| south.abs() > east.abs() * slope) as u16;
    let row = if east < 0.0 { 8 - row } else { row };
    if south < 0.0 { (16 - row) % 16 } else { row }
}

/// The animation clock of `unit` in `pose`; see `unit_visuals::pose_clock`.
pub(super) fn pose_clock(
    client: &Client,
    unit: &aoe_protocol::GameplayUnitState,
    pose: Pose,
) -> f64 {
    let live = client
        .presentation
        .live_tick(client.last_frame)
        .unwrap_or(client.village.tick as f64);
    let hz = f64::from(client.config.tick_hz.max(1));
    if let Some(aoe_protocol::NativeAction::AttackStarted(started)) = unit.native_action
        && aoe_assets::catalog::units::release_frame(pose).is_some()
    {
        return crate::unit_visuals::native_swing_clock(pose, live - started.0 as f64, hz);
    }
    crate::unit_visuals::pose_clock(
        pose,
        unit.kind,
        (client.village.last_shot.get(&unit.id).copied(), live, hz),
        client.last_frame,
    )
}

#[derive(Clone, Copy)]
struct Path {
    from: [f64; 2],
    to: [f64; 2],
    start_height: f64,
    end_height: f64,
    distance: f64,
    pose: Pose,
    native: Option<(SceneUnitKind, NativeAnimation, f64, bool)>,
    arc: f64,
    heading: u16,
}

// Share endpoint terrain samples and weapon art within this frame only.
// An attacker selects a slot, never the identity of the cached trajectory.
fn volley_path<'a>(
    slot: &mut Option<(&'a ProjectileState, Path)>,
    shot: &'a ProjectileState,
    catalogue: Option<&CivilisationArt>,
    ground: &impl Fn([f64; 2]) -> f64,
) -> Path {
    if let Some((previous, path)) = *slot
        && previous.from == shot.from
        && previous.to == shot.to
        && previous.kind == shot.kind
        && previous.launcher == shot.launcher
        && previous.chemistry == shot.chemistry
    {
        return path;
    }
    let from = shot.from.as_tiles();
    let to = shot.to.as_tiles();
    let launcher = shot.launcher.and_then(|id| catalogue?.launcher(id));
    let offset = launcher.map_or([0.0, 0.0, 1.0], |row| row.offset);
    let launch = f64::from(offset[2]).max(0.0);
    let origin = from;
    let from = muzzle(from, to, offset);
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let distance = (dx * dx + dy * dy).sqrt();

    let (pose, id, arc) = match shot.kind {
        ProjectileKind::Native(id) => (
            aoe_assets::catalog::units::projectile_pose(id).unwrap_or(Pose::Arrow),
            Some(id),
            aoe_assets::catalog::units::projectile_arc(id),
        ),
        kind => {
            let pose = match kind {
                ProjectileKind::Stone => Pose::Stone,
                ProjectileKind::Bolt => Pose::Bolt,
                ProjectileKind::Javelin => Pose::Javelin,
                _ => Pose::Arrow,
            };
            (pose, launcher.map(|row| row.projectile), ARC_PER_DISTANCE)
        }
    };

    let native = id.and_then(|id| civilisations::projectile(catalogue?, id, shot.chemistry));
    let path = Path {
        from,
        to,
        start_height: ground(origin) + launch,
        end_height: ground(to) + 1.0,
        distance,
        pose,
        native,
        arc,
        heading: native_heading(from, to),
    };
    *slot = Some((shot, path));
    path
}

pub(super) fn append(client: &Client, scene: &PreparedScene, units: &mut Vec<SceneUnit>) {
    // The newest tick advanced by the time since it arrived: the clock that
    // phases shooters' attack animations, so a shot leaves on their release
    // frame. A shot first seen in fog keeps the tick it was seen.
    let now = client
        .presentation
        .live_tick(client.last_frame)
        .unwrap_or(client.village.tick as f64)
        .max(client.village.tick as f64);
    let start = units.len();
    let catalogue = crate::game_assets::civilisation_art();
    let ground = |at| {
        scene
            .height(at)
            .unwrap_or_else(|| elevation_at_world(client, at))
    };
    let hz = f64::from(client.config.tick_hz.max(1));
    if client.village.projectiles.is_empty() && client.village.projectile_particles.is_empty() {
        return;
    }
    let mut paths = [None; 64];
    // Network IDs ascend, but effect IDs descend. Emit in scene order
    // so the common particle-free volley needs no radix-sort scratch.
    for shot in client.village.projectiles.iter().rev() {
        if now >= shot.impact.0 as f64 {
            continue;
        }
        let elapsed = (now - shot.launched.0 as f64).max(0.0);
        let duration = shot.impact.0.saturating_sub(shot.launched.0).max(1) as f64;
        let fraction = (elapsed / duration).clamp(0.0, 1.0);
        let slot = shot.attacker.map_or(0, |id| id.0 as usize % paths.len());
        let path = volley_path(&mut paths[slot], shot, catalogue.as_deref(), &ground);
        let Path {
            from,
            to,
            start_height,
            end_height,
            distance,
            pose,
            native,
            arc,
            heading,
        } = path;
        if pose == Pose::FireStream {
            continue;
        }
        let position = [
            from[0] + (to[0] - from[0]) * fraction,
            from[1] + (to[1] - from[1]) * fraction,
        ];
        if client
            .fog
            .state([position[0].floor() as i32, position[1].floor() as i32])
            != 2
        {
            continue;
        }
        let (height, slope) = flight(
            start_height,
            end_height,
            distance,
            native.map_or(arc, |(_, _, arc, _)| arc),
            fraction,
        );
        let (kind, frame) = if let Some((kind, clip, _, _)) = native {
            let phase = civilisations::projectile_phase(clip, elapsed / hz, slope);
            (kind, heading | phase << 4)
        } else {
            let frame = if matches!(pose, Pose::Arrow | Pose::Javelin | Pose::Bolt) {
                u16::from(flight_facing(from, to))
            } else if matches!(
                pose,
                Pose::GalleyArrow
                    | Pose::NativeArrow
                    | Pose::ScorpionBolt
                    | Pose::HeavyScorpionBolt
                    | Pose::BoardingHook
            ) {
                let source = aoe_assets::catalog::units::SPRITES[pose as usize];
                // The DAT direction rows for the arrow and hook contain pitch
                // cells with level flight in the center. Bolts use one cell.
                heading | (pitch(u16::from(source.stride), slope) << 4)
            } else {
                crate::unit_visuals::packed_frame(
                    pose,
                    0,
                    elapsed * 1000.0 / hz,
                    None,
                    now,
                    client.config.tick_hz,
                )
            };
            (SceneUnitKind::actor(pose as u16), frame)
        };
        let visual = aoe_rendering::SceneUnitVisual::new(true);
        let plain_arrow = matches!(pose, Pose::Arrow | Pose::NativeArrow | Pose::GalleyArrow)
            && !(shot.chemistry && native.is_some_and(|(_, _, _, burning)| burning));
        units.push(
            SceneUnit {
                id: particles::scene_id(shot.id, false),
                kind,
                position,
                visual: if plain_arrow {
                    visual.with_plain_arrow()
                } else {
                    visual.with_effect()
                },
                facing: 0,
                elevation_meters: height.max(ground(position)) as f32,
            }
            .with_actor_frame(frame),
        );
    }
    particles::append(client, scene, units, now);
    super::unit_scene::order(&mut units[start..]);
}

#[cfg(test)]
#[path = "tests/projectiles.rs"]
mod tests;
