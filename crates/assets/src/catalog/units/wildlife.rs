//! Typed actor lookups compiled from the Gaia roster, indexed by wire species.
use super::Pose;
use aoe_core::AnimalKind;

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
