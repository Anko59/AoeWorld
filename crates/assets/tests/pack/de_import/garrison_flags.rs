#[test]
fn real_de_building_garrison_flags_follow_the_dat_anchor_of_every_architecture() {
    let Ok(root) = std::env::var("AOE_DE_DIR") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let dat = aoe_assets::dat::de_civ::decode(
        &std::fs::read(root.join(aoe_assets::dat::de_civ::DAT_PATH)).unwrap(),
    )
    .unwrap();
    // Castle, Town Center and Monastery name a flag set per civilisation.
    for civ in 1..=dat.civs.len().min(40) {
        for id in [82usize, 109, 104] {
            let Some(unit) = dat.unit(civ, id).unwrap() else {
                continue;
            };
            let graphic = unit.creatable.unwrap().garrison_graphic;
            let set = dat.graphics[usize::try_from(graphic).expect("garrison graphic")]
                .as_ref()
                .unwrap();
            assert!(
                (1..=2).contains(&set.deltas.len()),
                "civ {civ} unit {id}: {} flags",
                set.deltas.len()
            );
            for delta in &set.deltas {
                let flag = dat.graphics[delta.graphic_id as usize].as_ref().unwrap();
                assert!(flag.file.contains("garrison_flag"), "{}", flag.file);
            }
        }
    }
}
