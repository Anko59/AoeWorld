use crate::catalog::units::{Pose, SPRITES};

#[test]
fn actor_animation_metadata_uses_dat_rows_and_individual_frame_durations() {
    for (pose, id, stride, millis, cells) in [
        (Pose::VillagerAttack, 201278, 60, 25, 961),
        (Pose::VillagerDie, 201281, 30, 50, 481),
        (Pose::HunterAttack, 201317, 30, 50, 481),
        (Pose::Butcher, 201602, 30, 50, 481),
        (Pose::HunterCarry, 201601, 60, 15, 961),
        (Pose::ShepherdWork, 203873, 30, 50, 481),
        (Pose::ShepherdDie, 203190, 60, 25, 961),
        (Pose::HunterDie, 201320, 60, 25, 961),
        (Pose::SheepStand, 203178, 60, 50, 960),
        (Pose::DeerWalk, 200768, 30, 25, 480),
        (Pose::BoarAttack, 202453, 45, 36, 721),
        (Pose::WolfAttack, 201382, 60, 28, 961),
        (Pose::FishingShipStand, 200803, 1, 200, 16),
        (Pose::FishingShipWalk, 200807, 1, 100, 16),
        (Pose::FishingShipWork, 201594, 1, 200, 16),
        (Pose::FisherWork, 203154, 60, 93, 961),
        (Pose::FarmerWork, 201600, 60, 50, 961),
    ] {
        let source = SPRITES[pose as usize];
        assert_eq!(
            (source.id, source.stride, source.millis, source.frames()),
            (id, stride, millis, cells)
        );
        assert_eq!(source.rows(), 16);
    }
}

/// Unpacks a projectile `facing | phase << 3` into the native SLP direction
/// block and pitch cell it draws, and whether it is mirrored.
fn cell(pose: Pose, packed: u8) -> (usize, usize, bool) {
    let source = SPRITES[pose as usize];
    let facing = usize::from(packed & 7);
    let row = [0, 1, 2, 3, 4, 3, 2, 1][facing];
    let frame = source.source_frame(row, usize::from(packed >> 3));
    let per = if pose == Pose::Arrow { 11 } else { 10 };
    (frame / per, frame % per, (1..=3).contains(&facing))
}

#[test]
fn projectile_facing_follows_the_cardinal_screen_directions() {
    use crate::catalog::units::projectile_facing as facing;
    // West is the unmirrored native row, east its mirror, level at cell 5.
    assert_eq!(cell(Pose::Arrow, facing(-1.0, 0.0)), (8, 5, false));
    assert_eq!(cell(Pose::Arrow, facing(1.0, 0.0)), (8, 5, true));
    assert_eq!(facing(1.0, 0.0) & 7, 2);
    assert_eq!(facing(-1.0, 0.0) & 7, 6);
    assert_eq!(facing(0.0, 1.0) & 7, 0);
    assert_eq!(facing(0.0, -1.0) & 7, 4);
    assert_eq!(cell(Pose::Javelin, facing(0.0, -1.0)).0, 16);
    assert_eq!(cell(Pose::Arrow, facing(0.0, -1.0)).0, 15);
}

#[test]
fn every_shooting_attack_releases_inside_its_animation() {
    use crate::catalog::units::release_frame;
    for (pose, expected) in [
        (Pose::HunterAttack, 10),
        (Pose::ArcherAttack, 15),
        (Pose::SkirmisherAttack, 19),
        (Pose::CrossbowmanAttack, 15),
        (Pose::ArbalesterAttack, 20),
        (Pose::HandCannoneerAttack, 15),
        (Pose::TrebuchetUnpackedAttack, 24),
        (Pose::EliteSkirmisherAttack, 19),
    ] {
        let release = release_frame(pose).unwrap();
        assert_eq!(release, expected, "native DE frame delay");
        assert!(release > 0 && release < SPRITES[pose as usize].stride);
    }
    // Poses without shot alignment play on the general animation clock.
    assert_eq!(release_frame(Pose::KnightAttack), None);
    assert_eq!(release_frame(Pose::MangonelAttack), Some(0));
}

#[test]
fn a_packs_animal_clips_replace_the_test_sheets_of_their_poses_only() {
    use crate::catalog::units::{
        NAMED_SLOTS,
        wildlife::{AnimalClip, with_clips},
    };
    let bindings = crate::de::unit_catalog::BINDINGS;
    let last = SPRITES.len() - 1;
    let clip = AnimalClip {
        pose: last as u16,
        unit: bindings[bindings.len() - 1].unit,
        sprite: 200_123,
        cells: 160,
        frames: 10,
        angles: 16,
        seconds: 0.1,
        replay: 0.0,
        terminal: false,
    };
    let sources = with_clips(&[clip]).unwrap();
    assert_eq!(sources[last].manifest_source(), "de/dat_123.sld");
    assert_eq!(sources[last].frames(), 160);
    assert_eq!(
        sources[NAMED_SLOTS].manifest_source(),
        SPRITES[NAMED_SLOTS].manifest_source()
    );
    let other = AnimalClip { unit: -1, ..clip };
    let named = AnimalClip { pose: 0, ..clip };
    let empty = AnimalClip { frames: 0, ..clip };
    for bad in [other, named, empty] {
        assert!(with_clips(&[bad]).is_err(), "{bad:?}");
    }
    assert!(with_clips(&[clip, clip]).is_err());
}
