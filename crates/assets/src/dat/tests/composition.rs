use super::*;

#[test]
fn composition_sorts_annexes_by_depth_but_keeps_each_delta_order() {
    let mut file = parse(&fixture(0)).unwrap();
    let annex = Annex {
        unit_id: 2,
        misplacement: [1.0, -0.5],
    };
    file.units[0].building.as_mut().unwrap().annexes = [
        annex,
        Annex {
            unit_id: -1,
            misplacement: [0.0; 2],
        },
        Annex {
            unit_id: -1,
            misplacement: [0.0; 2],
        },
        Annex {
            unit_id: -1,
            misplacement: [0.0; 2],
        },
    ];
    file.units[0].standing[0] = 3;
    let parts = file.building_composition(0).unwrap().parts;
    assert_eq!(
        parts.iter().map(|p| p.graphic_id).collect::<Vec<_>>(),
        [4, 3, 2]
    );
    assert_eq!(parts[0].misplacement, [1.0, -0.5]);
    assert_eq!(parts[1].misplacement, [0.0; 2]);
}

#[test]
fn cyclic_graphic_deltas_and_missing_annexes_fail_explicitly() {
    let mut file = parse(&fixture(0)).unwrap();
    file.units[0].standing[0] = 3;
    file.graphics.iter_mut().find(|g| g.id == 3).unwrap().deltas[0].graphic_id = 3;
    assert!(
        file.building_composition(0)
            .unwrap_err()
            .to_string()
            .contains("cyclic")
    );
    file.units[0].standing[0] = 2;
    file.units[0].building.as_mut().unwrap().annexes[0].unit_id = 999;
    assert!(
        file.building_composition(0)
            .unwrap_err()
            .to_string()
            .contains("missing annex")
    );
}

#[test]
fn building_composition_retains_damage_graphic_stages() {
    let mut bytes = fixture(0);
    let name = bytes.windows(5).position(|w| w == b"HOUS\0").unwrap();
    let start = name - (146 + 2 * 5 + 6);
    bytes[start + 146..start + 151].copy_from_slice(&[3, 0, 25, 0, 0]);
    bytes[start + 151..start + 156].copy_from_slice(&[4, 0, 75, 0, 0]);
    let file = parse(&bytes).unwrap();
    let stages = file.building_composition(0).unwrap().damage;
    assert_eq!(
        stages
            .iter()
            .map(|stage| (stage.damage_percent, stage.apply_mode))
            .collect::<Vec<_>>(),
        [(25, 0), (75, 0)]
    );
    assert!(stages.iter().all(|stage| !stage.parts.is_empty()));
}
