// Distinct, synthetic animation identities exercise the same native addressing
// without requiring the licensed game. Neutral livestock share the owned clip.
// A licensed pack brings its own descriptions (`wildlife::with_clips`).
macro_rules! action_code {
    (Idle) => {0};
    (Walk) => {1};
    (Run) => {2};
    (Attack) => {3};
    (Death) => {4};
    (Decay) => {5};
}
macro_rules! portable {
    ($(($animal:ident, $id:literal, $action:ident),)*) => {
        pub(super) const SOURCES: [ActorSource; COUNT] = {
            let mut clips=[generated::SPRITES[0];COUNT];
            $(if Pose::$animal as usize >= NAMED_SLOTS {
                let action=action_code!($action);
                clips[Pose::$animal as usize-NAMED_SLOTS]=ActorSource::animal(
                    216_000 + $id * 6 + action,
                    native::Graphic {
                        stem:concat!("fixture_",stringify!($id),"_",stringify!($action)),
                        cells:64,seconds:0.1,replay_delay:0.0,angles:16,stride:4
                    },false);
            })*
            clips
        };
    };
}
const COUNT: usize = Pose::NeutralCapybaraDecay as usize + 1 - NAMED_SLOTS;
aoe_core::unit_roster!(animal_bindings portable);
