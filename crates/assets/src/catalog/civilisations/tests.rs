use super::*;

#[test]
fn licensed_graphic_descriptors_use_native_timing_and_validate_references() {
    let clip = NativeAnimation {
        id: 26,
        frames: 24,
        source_frames: 24,
        rows: 16,
        frame_seconds: 0.04,
        replay_seconds: 0.12,
        scale: 1,
    };
    assert_eq!(clip.frame_count(), 384);
    assert_eq!(clip.phase(0.419, false), 10);
    assert_eq!(clip.phase(1.01, true), 23);
    assert_eq!(clip.phase(1.15, true), 1);
    let mut art = CivilisationArt {
        dat_blake3: "3".repeat(64),
        animations: vec![clip],
        projectiles: vec![ProjectileArt {
            id: 47,
            art: 0,
            arc: -0.16,
            chemistry: Some(0),
        }],
        launchers: vec![Launcher {
            id: 5,
            projectile: 47,
            offset: [0.0, 0.5, 2.5],
        }],
        ..Default::default()
    };
    let encoded = art.encode();
    let decoded = CivilisationArt::decode(&encoded).unwrap();
    assert_eq!(decoded.projectile(47).unwrap().arc, -0.16);
    assert_eq!(decoded.launcher(5).unwrap().offset[2], 2.5);
    assert_eq!(decoded.projectile(47).unwrap().chemistry, Some(0));
    assert_eq!(decoded.animations[0].phase(0.419, false), 10);
    assert!(CivilisationArt::decode(&[&encoded[..], &[0]].concat()).is_err());
    assert!(CivilisationArt::decode(&encoded[..encoded.len() - 1]).is_err());
    art.launchers[0].offset[2] = f32::NAN;
    assert!(CivilisationArt::decode(&art.encode()).is_err());
    art.launchers[0].offset[2] = 2.5;
    art.projectiles[0].chemistry = Some(42);
    assert!(CivilisationArt::decode(&art.encode()).is_err());
    art.projectiles[0].chemistry = None;
    art.projectiles[0].art = 42;
    assert!(CivilisationArt::decode(&art.encode()).is_err());
}

#[test]
fn sampled_poses_switch_on_the_original_cell_boundaries() {
    let clip = NativeAnimation {
        id: 26,
        frames: 4,
        source_frames: 8,
        rows: 16,
        frame_seconds: 0.125,
        replay_seconds: 0.25,
        scale: 1,
    };
    assert_eq!(
        [0, 1, 2, 3].map(|sample| clip.source_phase(sample)),
        [0, 2, 4, 7]
    );
    assert_eq!(clip.phase(0.249, false), 0);
    assert_eq!(clip.phase(0.250, false), 1);
    assert_eq!(clip.phase(0.800, false), 2);
    assert_eq!(clip.phase(0.875, false), 3);
    assert_eq!(clip.phase(1.125, true), 3);
    assert_eq!(clip.phase(1.250, true), 0);
}

#[test]
fn building_damage_chooses_the_latest_crossed_damage_threshold() {
    let building = BuildingArt {
        civ: 2,
        id: 15,
        idle: Some(11),
        open: Some(15),
        construction: Some(12),
        death: Some(13),
        rubble: Some(14),
        garrison: Some(16),
        damaged: vec![
            DamageArt {
                percent: 25,
                graphic: 21,
                replace: false,
            },
            DamageArt {
                percent: 60,
                graphic: 22,
                replace: true,
            },
        ],
    };
    assert!(building.damage(76, 100).is_none());
    assert_eq!(building.damage(75, 100).unwrap().graphic, 21);
    assert!(building.damage(40, 100).unwrap().replace);
    assert!(building.damage(0, 0).is_none());
}
