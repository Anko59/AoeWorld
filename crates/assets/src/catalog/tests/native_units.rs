use crate::catalog::units::{Pose, SPRITES};

#[test]
fn every_spawned_unit_pose_uses_all_native_cells_and_dat_timing() {
    assert_eq!(SPRITES.len(), Pose::NeutralCapybaraDecay as usize + 1);
    for (pose, source) in SPRITES.iter().copied().enumerate() {
        if matches!(pose, 72 | 73 | 120 | 223) {
            continue;
        }
        assert!(source.manifest_source().starts_with("de/"), "pose {pose}");
        assert_eq!(source.sample_step(), 1, "pose {pose}");
        assert!(matches!(source.rows(), 1 | 8 | 16 | 32), "pose {pose}");
        assert_eq!(
            source.selected_frames(),
            usize::from(source.stride) * source.rows()
        );
        assert!(source.frame_millis().is_finite() && source.frame_millis() >= 0.0);
        for row in 0..source.rows() {
            for phase in 0..usize::from(source.stride) {
                // A sheet may hold more cells than the DAT's declared frames
                // (the Heavy Demolition Ship's sinking has ten for seven).
                let native_stride = source.native_stride();
                let expected = if source.stride == 1 && native_stride > 1 {
                    row * native_stride + native_stride - 1
                } else {
                    row * usize::from(source.stride) + phase
                };
                assert_eq!(source.source_frame(row, phase), expected, "pose {pose}");
            }
        }
    }
}

#[test]
fn imperial_unit_bindings_select_each_dat_identity_for_all_actions() {
    use crate::de::unit_catalog::{Action, BINDINGS};
    for (name, id) in [
        ("TwoHandedSwordsman", 473),
        ("Champion", 567),
        ("Halberdier", 359),
        ("Arbalester", 492),
        ("Cavalier", 283),
        ("Paladin", 569),
        ("Hussar", 441),
        ("CappedRam", 422),
        ("SiegeRam", 548),
        ("Onager", 550),
        ("CavalryArcher", 39),
        ("HeavyCavalryArcher", 474),
        ("CamelRider", 329),
        ("HeavyCamelRider", 330),
        ("Scorpion", 279),
        ("HeavyScorpion", 542),
        ("HandCannoneer", 5),
        ("BombardCannon", 36),
        ("Trebuchet", 331),
        ("TrebuchetUnpacked", 42),
        ("Petard", 440),
        ("SiegeOnager", 588),
    ] {
        for (suffix, action) in [
            ("Stand", Action::Idle),
            ("Walk", Action::Walk),
            ("Attack", Action::Attack),
            ("Die", Action::Death),
            ("Decay", Action::Decay),
        ] {
            let pose = format!("{name}{suffix}");
            let binding = BINDINGS
                .iter()
                .find(|b| format!("{:?}", b.pose) == pose)
                .unwrap_or_else(|| panic!("missing {pose}"));
            assert_eq!(binding.unit, id, "{pose}");
            assert_eq!(
                std::mem::discriminant(&binding.action),
                std::mem::discriminant(&action)
            );
            assert!(SPRITES[binding.pose as usize].is_native(), "{pose}");
        }
    }
}

#[test]
fn the_gaia_roster_binds_every_action_to_its_own_object() {
    use crate::catalog::units::wildlife::{NEUTRAL, decay_pair, poses};
    use crate::de::unit_catalog::BINDINGS;
    use aoe_core::AnimalKind;

    assert!(NEUTRAL.windows(2).all(|p| p[0] < p[1]));
    let mut seen = std::collections::BTreeSet::new();
    for species in AnimalKind::ALL {
        let p = poses(species);
        let mut clips = vec![p.stand, p.walk, p.die, decay_pair(p.die).unwrap().1];
        if species.is_predator() {
            clips.push(p.run);
        }
        if species.rules().attack > 0 {
            clips.push(p.attack);
        }
        if species.is_herdable() {
            let neutral = [
                p.neutral_stand,
                p.neutral_walk,
                p.neutral_die,
                decay_pair(p.neutral_die).unwrap().1,
            ];
            for (owned, wild) in clips.iter().zip(neutral) {
                assert!(crate::catalog::runtime::actor_maskable(*owned as usize));
                assert!(!crate::catalog::runtime::actor_maskable(wild as usize));
                assert_eq!(SPRITES[*owned as usize].id, SPRITES[wild as usize].id);
            }
            clips.extend(neutral);
        }
        for clip in clips {
            assert!(seen.insert(clip as usize));
            let binding = BINDINGS.iter().find(|b| b.pose == clip).unwrap();
            assert_eq!(binding.unit, species.rules().native_id as i16);
            let sprite = SPRITES[clip as usize];
            assert_eq!(sprite.rows(), 16);
            assert!(sprite.is_native() && sprite.frame_millis() > 0.0);
        }
    }
    assert_eq!(seen.len(), 388);
    assert_eq!(BINDINGS.len() + 4, SPRITES.len());
}
