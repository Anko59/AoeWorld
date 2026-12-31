//! Native animation working-set demand, independent of physical atlas placement.
use super::*;

// A volley can reuse a handful of streamed cells thousands of times.
// Only skip demand after a visible instance has requested this exact
// cell. Collisions repeat a lookup and never discard a different cell.
fn visible_demand(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    effects: &mut [Option<(SceneUnitKind, u16)>; 64],
) -> bool {
    let key = (unit.kind, unit.actor_frame());
    let slot = if unit.visual.effect() {
        unit.kind
            .actor_slot()
            .map(|id| (id * 17 + usize::from(key.1)) % effects.len())
    } else {
        None
    };
    if slot.is_some_and(|i| effects[i] == Some(key)) {
        return false;
    }
    let Some([left, top, right, bottom]) = scene_unit_bounds(art, unit, camera, 0) else {
        return false;
    };
    if right < 0.0 || bottom < 0.0 || left > camera.viewport[0] || top > camera.viewport[1] {
        return false;
    }
    if let Some(i) = slot {
        effects[i] = Some(key);
    }
    true
}

/// Requested cell, drawable substitute (zero is cold), and whether this layer
/// must be present before the scene can draw.
pub fn scene_native_substitutes(
    art: &GameArt,
    units: &[SceneUnit],
    resources: &[SceneResource],
    camera: SceneCamera,
    animation: usize,
) -> Vec<(u32, u32, bool)> {
    use std::collections::BTreeSet;
    let mut result = Vec::new();
    let choose = |frame: GameFrame, frames: &[GameFrame], index, stride, looping| {
        if frames.is_empty() {
            art.resident_frame(frame)
        } else {
            art.animation_fallback(frames, index, stride, looping)
        }
    };
    let mut effects = [None; 64];
    for &unit in units {
        let blocks = !actor_frames::transient(unit);
        if unit.kind.building_side().is_some() {
            let mut choices = Vec::new();
            let mut visible = BTreeSet::new();
            village::building_select(
                art,
                unit,
                camera,
                animation,
                0,
                &mut |frame, frames, index, stride| {
                    if frame.stream != 0 {
                        choices.push((
                            frame.stream,
                            choose(frame, frames, index, stride, blocks).map_or(0, |f| f.stream),
                            blocks,
                        ));
                    }
                    frame
                },
                &mut |(_, frame, _, _)| {
                    if frame.stream != 0 {
                        visible.insert(frame.stream);
                    }
                },
            );
            for id in visible {
                let mut found = false;
                for &pair in choices.iter().filter(|(requested, _, _)| *requested == id) {
                    result.push(pair);
                    found = true;
                }
                if !found {
                    result.push((
                        id,
                        if art
                            .resident
                            .get(id as usize - 1)
                            .is_some_and(Option::is_some)
                        {
                            id
                        } else {
                            0
                        },
                        blocks,
                    ));
                }
            }
            continue;
        }
        if !visible_demand(art, unit, camera, &mut effects) {
            continue;
        }
        let Some((frames, stride, _)) = village::frames(art, unit) else {
            continue;
        };
        let phase =
            usize::from(unit.actor_frame() >> if unit.kind.native_directions() { 4 } else { 3 })
                .min(stride - 1);
        let (index, _) = unit_frame_index(unit, stride, phase, frames.len() / stride);
        let requested = frames[index];
        if requested.stream != 0 {
            result.push((
                requested.stream,
                actor_frames::resident_frame(art, unit, frames, index, stride)
                    .map_or(0, |f| f.stream),
                blocks,
            ));
        }
    }
    for &resource in resources {
        if !environment::present(art, resource) {
            if let Some((frame, shadow)) = resource_presentation_at(art, resource, animation) {
                for (frame, resolved) in
                    std::iter::once((frame, scenery::resident(art, resource, frame)))
                        .chain(shadow.map(|f| (f, art.resident_frame(f))))
                {
                    if frame.stream != 0
                        && resource_sprite_bounds(resource, frame, camera).is_some()
                    {
                        result.push((frame.stream, resolved.map_or(0, |f| f.stream), true));
                    }
                }
            }
            continue;
        }
        let mut choices = Vec::new();
        let mut visible = BTreeSet::new();
        environment::frames_select(
            art,
            resource,
            animation,
            &mut |frame, frames, index, stride| {
                if frame.stream != 0 {
                    choices.push((
                        frame.stream,
                        choose(frame, frames, index, stride, true).map_or(0, |f| f.stream),
                        true,
                    ));
                }
                frame
            },
            &mut |frame| {
                if frame.stream != 0 && resource_sprite_bounds(resource, frame, camera).is_some() {
                    visible.insert(frame.stream);
                }
            },
        );
        result.extend(
            choices
                .into_iter()
                .filter(|(id, _, _)| visible.contains(id)),
        );
    }
    // Coverage combines semantic users and deduplicates the pinned IDs. Keep
    // each user's choice here instead of instantiating another tuple sort.
    result
}

/// Visible native cells, deduplicated independently of their current residency.
pub fn scene_native_frames(
    art: &GameArt,
    units: &[SceneUnit],
    camera: SceneCamera,
    animation: usize,
) -> Vec<u32> {
    demand(art, units, camera, animation, false).0
}

/// Visible transients and two source phases of lookahead. Both can stream
/// during play, but visible cells can claim atlas space ahead of future poses.
pub fn scene_native_prefetch(
    art: &GameArt,
    units: &[SceneUnit],
    camera: SceneCamera,
    animation: usize,
) -> (Vec<u32>, Vec<u32>) {
    demand(art, units, camera, animation, true)
}

fn demand(
    art: &GameArt,
    units: &[SceneUnit],
    camera: SceneCamera,
    animation: usize,
    prefetch: bool,
) -> (Vec<u32>, Vec<u32>) {
    use std::collections::BTreeSet;
    let mut current = BTreeSet::new();
    let mut upcoming = BTreeSet::new();
    let mut effects = [None; 64];
    for &unit in units {
        let transient = actor_frames::transient(unit);
        let ahead = match (prefetch, transient) {
            (false, true) => continue,
            (false, false) => 0..=0,
            (true, false) => 1..=2,
            (true, true) if unit.kind.imported_building() => 0..=0,
            (true, true) => 0..=2,
        };
        let mut require = |id, offset| {
            if id != 0 {
                if offset == 0 {
                    current.insert(id);
                } else {
                    upcoming.insert(id);
                }
            }
        };
        if unit.kind.building_side().is_some() {
            for offset in ahead {
                village::building_ahead(
                    art,
                    unit,
                    camera,
                    animation,
                    offset * 100,
                    &mut |(_, frame, _, _)| require(frame.stream, offset),
                );
            }
            continue;
        }
        if unit.kind.actor_slot().is_none() {
            continue;
        }
        if !visible_demand(art, unit, camera, &mut effects) {
            continue;
        }
        let Some((frames, stride, _)) = village::frames(art, unit) else {
            continue;
        };
        let phase =
            usize::from(unit.actor_frame() >> if unit.kind.native_directions() { 4 } else { 3 })
                .min(stride - 1);
        for offset in ahead {
            let next = if transient {
                (phase + offset).min(stride - 1)
            } else {
                (phase + offset) % stride
            };
            let (index, _) = unit_frame_index(unit, stride, next, frames.len() / stride);
            require(frames[index].stream, offset);
        }
    }
    let future = upcoming.difference(&current).copied().collect();
    (current.into_iter().collect(), future)
}

/// Native resource cells share the same visible LRU as units and buildings.
pub fn scene_resource_native_frames(
    art: &GameArt,
    resources: &[SceneResource],
    camera: SceneCamera,
    animation: usize,
) -> Vec<u32> {
    let mut required = std::collections::BTreeSet::new();
    for &r in resources {
        if !environment::present(art, r) {
            if let Some((frame, shadow)) = resource_presentation_at(art, r, animation) {
                for frame in std::iter::once(frame).chain(shadow) {
                    if frame.stream != 0 && resource_sprite_bounds(r, frame, camera).is_some() {
                        required.insert(frame.stream);
                    }
                }
            }
            continue;
        }
        environment::frames(art, r, animation, &mut |f| {
            if f.stream != 0 && resource_sprite_bounds(r, f, camera).is_some() {
                required.insert(f.stream);
            }
        });
    }
    required.into_iter().collect()
}
