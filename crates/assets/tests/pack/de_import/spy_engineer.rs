//! An editor unit can have several tasks. Check the actual animation selected.
use aoe_assets::{catalog::units::Pose, de::unit_catalog};
use std::path::Path;

#[test]
fn real_all_unit_specialists_have_distinct_team_coloured_figures() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let root = Path::new(&root);
    let selected = unit_catalog::resolve(root).unwrap();
    use Pose::*;
    for (unit, icon, stem, poses) in [
        (
            1145,
            299,
            "u_inf_ninja_",
            [SpyStand, SpyWalk, SpyAttack, SpyDie, SpyDecay],
        ),
        (
            222,
            329,
            "u_vil_female_builder_",
            [
                EngineerStand,
                EngineerWalk,
                EngineerWork,
                EngineerDie,
                EngineerDecay,
            ],
        ),
    ] {
        for pose in poses {
            let row = selected.iter().find(|r| r.pose == pose as usize).unwrap();
            assert_eq!((row.unit, row.icon), (unit, icon));
            let file = &row.parts[0].animation.file;
            assert!(file.starts_with(stem), "{pose:?} uses {file}");
            if pose == EngineerWork {
                assert!(file.contains("_task"));
            }
            if pose == poses[0] {
                let path = root
                    .join("resources/_common/drs/graphics")
                    .join(format!("{file}.sld"));
                let frames = aoe_assets::sld::parse(&std::fs::read(path).unwrap()).unwrap();
                assert!(frames.iter().any(|frame| {
                    frame
                        .player
                        .as_ref()
                        .is_some_and(|layer| layer.pixels.iter().any(|p| p[0] > 0))
                }));
            }
        }
    }
}
