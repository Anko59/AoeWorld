use super::*;

#[wasm_bindgen_test]
fn cold_deaths_precede_covered_updates_and_never_block_presentation() {
    let mut art = art();
    art.resident = vec![None; 100];
    art.resident[0] = Some(aoe_rendering::AtlasAddress::WHITE);
    let mut choices: Vec<_> = (2..=33).map(|id| (id, 1, true)).collect();
    choices.extend([(34, 0, true), (35, 1, false), (36, 0, false)]);
    let coverage = NativeCoverage::new(&art, &choices);
    let mut required: Vec<_> = (2..=34).collect();
    let cold = coverage.prioritize(&mut required);
    coverage.admit_transients(&art, &mut required, cold, vec![35, 36]);
    assert_eq!(cold, 1);
    assert_eq!(&required[..2], &[34, 36]);
    assert_eq!(&required[2..4], &[2, 35]);
    assert_eq!(&required[4..], &(3..=33).collect::<Vec<_>>());
    assert!(!coverage.ready(&art, &required[..cold]));
    art.resident[33] = art.resident[0];
    assert!(coverage.ready(&art, &required[..cold]));
    art.resident[0] = None;
    assert!(!coverage.ready(&art, &required[..cold]));
}

#[wasm_bindgen_test]
fn resident_corpses_do_not_spend_the_turn_of_a_pending_death_pose() {
    let mut art = art();
    art.resident = vec![None; 33];
    art.resident[16..32].fill(Some(aoe_rendering::AtlasAddress::WHITE));
    let mut choices: Vec<_> = (1..=16).map(|id| (id, 17, true)).collect();
    choices.extend((17..=32).map(|id| (id, id, false)));
    choices.push((33, 32, false));
    let coverage = NativeCoverage::new(&art, &choices);
    let mut required: Vec<_> = (1..=16).collect();
    let cold = coverage.prioritize(&mut required);
    coverage.admit_transients(&art, &mut required, cold, (17..=33).collect());
    let uploads: Vec<_> = required
        .iter()
        .copied()
        .filter(|&id| !resident(&art, id))
        .collect();
    assert_eq!(&uploads[..3], &[1, 33, 2]);
    required.sort_unstable();
    assert_eq!(required, (1..=33).collect::<Vec<_>>());
}

#[wasm_bindgen_test]
fn resident_loops_do_not_spend_the_turn_of_a_pending_loop() {
    let mut art = art();
    art.resident = vec![None; 33];
    art.resident[..16].fill(Some(aoe_rendering::AtlasAddress::WHITE));
    let mut choices: Vec<_> = (1..=16).map(|id| (id, id, true)).collect();
    choices.push((17, 1, true));
    choices.extend((18..=33).map(|id| (id, 1, false)));
    let coverage = NativeCoverage::new(&art, &choices);
    let mut required: Vec<_> = (1..=17).collect();
    let cold = coverage.prioritize(&mut required);
    coverage.admit_transients(&art, &mut required, cold, (18..=33).collect());
    assert_eq!(required, (1..=33).collect::<Vec<_>>());
}
