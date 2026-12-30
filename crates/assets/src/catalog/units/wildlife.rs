//! Typed actor lookups compiled from the Gaia roster, indexed by wire species.
use super::{ActorSource, NAMED_SLOTS, Pose, SPRITES, native};
use aoe_core::AnimalKind;
use serde::{Deserialize, Serialize};

/// How one regional animal pose is drawn. The importer reads it from the
/// licensed game and keeps it in the actor pack's manifest, beside the frames.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct AnimalClip {
    pub pose: u16,
    pub unit: i16,
    pub sprite: u32,
    pub cells: u16,
    pub frames: u16,
    pub angles: u16,
    pub seconds: f32,
    pub replay: f32,
    pub terminal: bool,
}

/// The stock actors with the pack's regional animals in place of the test
/// sheets. A pose the pack does not describe keeps its test sheet, which no
/// licensed pack holds, so it draws as a placeholder.
pub fn with_clips(clips: &[AnimalClip]) -> Result<Vec<ActorSource>, &'static str> {
    let mut sources = SPRITES.to_vec();
    let bindings = crate::de::unit_catalog::BINDINGS;
    let mut seen = std::collections::BTreeSet::new();
    for clip in clips {
        let pose = usize::from(clip.pose);
        // Animal poses close the named list, so their bindings close it too.
        let unit = (NAMED_SLOTS..sources.len())
            .contains(&pose)
            .then(|| bindings[bindings.len() - (sources.len() - pose)].unit);
        if unit != Some(clip.unit) || !seen.insert(pose) {
            return Err("Animal art of another version; run make assets-import-de");
        }
        let graphic = clip
            .sprite
            .checked_sub(200_000)
            .ok_or("Invalid animal graphic")?;
        if clip.frames == 0
            || clip.frames > u16::from(u8::MAX)
            || clip.angles != 16
            || u32::from(clip.frames) * u32::from(clip.angles) > u32::from(clip.cells)
            || !(clip.seconds > 0.0 && clip.seconds.is_finite())
            || !(clip.replay >= 0.0 && clip.replay.is_finite())
        {
            return Err("Invalid animal clip");
        }
        // Read once a session: at most one name per pose stays for its life.
        let stem = Box::leak(format!("dat_{graphic}").into_boxed_str());
        sources[pose] = ActorSource::animal(
            clip.sprite,
            native::Graphic {
                stem,
                cells: clip.cells,
                seconds: clip.seconds,
                replay_delay: clip.replay,
                angles: clip.angles,
                stride: clip.frames,
            },
            clip.terminal,
        );
    }
    Ok(sources)
}

#[derive(Clone, Copy)]
pub struct Poses {
    pub stand: Pose,
    pub walk: Pose,
    pub run: Pose,
    pub attack: Pose,
    pub die: Pose,
    pub neutral_stand: Pose,
    pub neutral_walk: Pose,
    pub neutral_die: Pose,
}

macro_rules! clips {
    ([$([$stand:ident, $walk:ident, $run:ident, $attack:ident, $die:ident, $ns:ident, $nw:ident, $nd:ident],)*]
     [$(($fall:ident, $decay:ident),)*]
     [$($neutral:ident,)*]) => {
        const POSES: [Poses; AnimalKind::ALL.len()] = [
            $(Poses {
                stand: Pose::$stand, walk: Pose::$walk, run: Pose::$run,
                attack: Pose::$attack, die: Pose::$die,
                neutral_stand: Pose::$ns, neutral_walk: Pose::$nw, neutral_die: Pose::$nd,
            },)*
        ];
        pub const NEUTRAL: &[usize] = &[$(Pose::$neutral as usize,)*];
        pub fn decay_pair(pose: Pose) -> Option<(Pose, Pose)> {
            match pose {
                $(Pose::$fall | Pose::$decay => Some((Pose::$fall, Pose::$decay)),)*
                _ => None,
            }
        }
    };
}
aoe_core::unit_roster!(animal_clips clips);

pub fn poses(kind: AnimalKind) -> Poses {
    POSES[kind as usize]
}

pub fn neutral(index: usize) -> bool {
    NEUTRAL.binary_search(&index).is_ok()
}
