use super::*;

/// A transient one-shot may be cold while the rest of the world keeps drawing.
pub(super) fn transient(unit: SceneUnit) -> bool {
    unit.visual.effect()
        || unit.kind.is_corpse()
        || unit.kind.imported_corpse()
        || unit.kind.rubble()
        || (unit.kind.building_side().is_some() && unit.visual.moving())
}

pub(super) fn resident_frame(
    art: &GameArt,
    unit: SceneUnit,
    frames: &[GameFrame],
    index: usize,
    stride: usize,
) -> Option<GameFrame> {
    art.animation_fallback(frames, index, stride, !transient(unit))
}

pub(super) fn sprite_direction(facing: u8) -> (usize, bool) {
    let facing = facing % 8;
    let row = [0_usize, 1, 2, 3, 4, 3, 2, 1][usize::from(facing)];
    (row, matches!(facing, 1..=3))
}

pub(super) fn unit_direction(unit: SceneUnit, rows: usize) -> (usize, bool) {
    if unit.kind == SceneUnitKind::Stone {
        return (0, false);
    }
    if unit.kind.is_imported() {
        let heading = usize::from(unit.facing & 15);
        return match rows {
            9 if heading > 8 => (16 - heading, true),
            9 => (heading, false),
            5 => {
                let step = ((heading + 1) / 2) % 8;
                (step.min(8 - step), step > 4)
            }
            _ => (heading * rows / 16, false),
        };
    }
    if unit.kind.native_directions() {
        // DE starts east, clockwise; scene headings start south through east.
        return (usize::from(unit.facing & 15) * rows / 16, false);
    }
    sprite_direction(unit.facing)
}

pub(super) fn unit_frame_index(
    unit: SceneUnit,
    stride: usize,
    phase: usize,
    rows: usize,
) -> (usize, bool) {
    let (direction, mirrored) = unit_direction(unit, rows);
    (direction * stride + phase % stride.max(1), mirrored)
}

pub fn actor_frame_index(facing: u8, stride: usize, phase: usize) -> (usize, bool) {
    let (direction, mirrored) = sprite_direction(facing);
    (direction * stride + phase % stride.max(1), mirrored)
}

pub(super) fn drawn(
    art: &GameArt,
    unit: SceneUnit,
    frames: &[GameFrame],
    stride: usize,
    animated: bool,
    animation: usize,
) -> Option<(GameFrame, bool, usize)> {
    let phase = if unit.kind.actor_slot().is_some() {
        usize::from(unit.actor_frame() >> if unit.kind.native_directions() { 4 } else { 3 })
            .min(stride - 1)
    } else if animated {
        if unit.kind == SceneUnitKind::VillagerFishing {
            animation / 8
        } else {
            animation
        }
    } else {
        0
    };
    let (index, flipped) = unit_frame_index(unit, stride, phase, frames.len() / stride);
    let (frame, actual) = art.indexed_fallback(frames, index, stride, !transient(unit))?;
    Some((world_frame(frame), flipped, actual))
}
