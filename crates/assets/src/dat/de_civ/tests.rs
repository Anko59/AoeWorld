use super::{units::Sounds, *};

#[test]
fn reads_sparse_civs_techs_and_unknown_effect_commands() {
    let bytes = fixture();
    let dat = parse(&bytes).unwrap();
    assert_eq!(dat.civs.len(), 2);
    assert_eq!(dat.civs[1].name, "Sample");
    assert_eq!(dat.civs[1].tree_effect, 0);
    assert_eq!(dat.civs[1].team_effect, 1);
    assert_eq!(dat.civs[1].resources, [2.5]);
    assert!(dat.unit(1, 0).unwrap().is_none());
    let unit = dat.unit(1, 1).unwrap().unwrap();
    assert_eq!((unit.id, unit.class, unit.hp), (1, 6, 80));
    assert_eq!(unit.language_name, 1234);
    assert_eq!(unit.standing, [3, -1]);
    assert_eq!(unit.resource_decay, 0.125);
    assert_eq!(unit.work_rate, Some(1.5));
    let sounds = Sounds {
        created: 100,
        selected: 103,
        attack: 105,
        moving: 100,
    };
    assert_eq!(unit.sounds, sounds);
    let combat = unit.combat.unwrap();
    assert_eq!(combat.attacks, [(4, 7)]);
    assert_eq!(combat.launch_offset, [-0.125, 0.375, 2.25]);
    assert_eq!(unit.creatable.unwrap().locations[0].time, 13);
    let graphic = dat.graphics[3].as_ref().unwrap();
    assert_eq!(
        (graphic.frames, graphic.angles, graphic.mirror_mode),
        (10, 16, 6)
    );
    assert_eq!(graphic.sounds, [103].into());
    assert_eq!(dat.techs[0].civ, 1);
    assert_eq!(dat.techs[0].effect, 1);
    assert_eq!(dat.effects[1].commands, [(199, -1, 6, 77, 2.5)]);
}

#[test]
fn rejects_bad_version_counts_references_and_trailing_or_truncated_data() {
    let mut bytes = fixture();
    let mut wrong_version = bytes.clone();
    wrong_version[6] = b'1';
    assert!(parse(&wrong_version).is_err());
    let mut oversized = bytes.clone();
    oversized[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(parse(&oversized).is_err());
    let mut bad_ref = bytes.clone();
    let civ = bad_ref.windows(6).position(|w| w == b"Sample").unwrap() + 6;
    bad_ref[civ + 4] = 15;
    assert!(parse(&bad_ref).is_err());
    assert!(parse(&bytes[..bytes.len() - 1]).is_err());
    bytes.push(0);
    assert!(parse(&bytes).is_err());
}

pub(crate) fn fixture() -> Vec<u8> {
    let mut b = b"VER 8.9\0".to_vec();
    // Empty restrictions, colours and sounds, followed by a sparse graphic table.
    zeros(&mut b, 8);
    b.extend(4_u16.to_le_bytes());
    zeros(&mut b, 3 * 4);
    b.extend(1_i32.to_le_bytes());
    graphic(&mut b);
    // Fixed terrain layout.
    zeros(&mut b, 140);
    for _ in 0..200 {
        zeros(&mut b, 8);
        name(&mut b, "");
        name(&mut b, "");
        zeros(&mut b, 28);
        name(&mut b, "");
        zeros(&mut b, 364);
    }
    zeros(&mut b, 63 + 8);
    b.extend(2_i32.to_le_bytes()); // effects
    name(&mut b, "Tree");
    zeros(&mut b, 2);
    name(&mut b, "Team");
    b.extend([1, 0, 199]);
    for field in [-1_i16, 6, 77] {
        b.extend(field.to_le_bytes());
    }
    b.extend(2.5_f32.to_le_bytes());
    zeros(&mut b, 4); // shared unit headers
    b.extend([2, 0]);
    civ(&mut b, "Neutral", -1, -1, false);
    civ(&mut b, "Sample", 0, 1, true);
    b.extend([1, 0]); // techs
    zeros(&mut b, 29);
    b.extend(1_i16.to_le_bytes()); // owned by civ 1
    zeros(&mut b, 10);
    b.extend(1_i16.to_le_bytes()); // effect 1
    zeros(&mut b, 12);
    name(&mut b, "Private research");
    zeros(&mut b, 3 + 28 + 9); // repeatability, no locations, globals, empty graph
    b
}

fn civ(b: &mut Vec<u8>, label: &str, tree: i16, team: i16, unit: bool) {
    b.push(1);
    name(b, label);
    b.extend([1, 0]);
    b.extend(tree.to_le_bytes());
    b.extend(team.to_le_bytes());
    b.extend(2.5_f32.to_le_bytes());
    b.extend([0, 2, 0]); // icon, unit slots
    zeros(b, 4);
    b.extend(i32::from(unit).to_le_bytes());
    if unit {
        let mut base = [0_u8; 158 + 22];
        base[0] = 70;
        base[1..3].copy_from_slice(&1_i16.to_le_bytes());
        base[3..7].copy_from_slice(&1234_i32.to_le_bytes());
        base[11..13].copy_from_slice(&6_i16.to_le_bytes());
        base[13..17].copy_from_slice(&[3, 0, 255, 255]);
        base[81..85].copy_from_slice(&0.125_f32.to_le_bytes());
        base[17..19].copy_from_slice(&3_i16.to_le_bytes()); // dying graphic
        base[22..24].copy_from_slice(&80_i16.to_le_bytes());
        base[162..166].copy_from_slice(&100_u32.to_le_bytes()); // created
        base[170..174].copy_from_slice(&103_u32.to_le_bytes()); // selected
        b.extend(base);
        name(b, "Synthetic object");
        b.extend([1, 0, 1, 0]); // copy and base IDs
        zeros(b, 4 + 41 + 6); // speed, movement and default task settings
        b.extend(1.5_f32.to_le_bytes());
        zeros(b, 2 + 1 + 4); // drop sites, swap group, legacy sounds
        b.extend(105_u32.to_le_bytes()); // attack
        b.extend(100_u32.to_le_bytes()); // move
        zeros(b, 1 + 2); // run pattern, tasks
        zeros(b, 2); // base armour
        for field in [1_i16, 4, 7, 0] {
            // one attack and no armour entries
            b.extend(field.to_le_bytes());
        }
        zeros(b, 25); // through release frame
        for offset in [-0.125_f32, 0.375, 2.25] {
            b.extend(offset.to_le_bytes());
        }
        zeros(b, 43); // remaining combat fields
        zeros(b, 18); // three disabled cost slots
        b.extend([1, 0, 13, 0]); // one location with thirteen seconds of training
        zeros(b, 7 + 97);
    }
}

fn graphic(b: &mut Vec<u8>) {
    name(b, "Synthetic graphic");
    name(b, "synthetic_x1");
    name(b, "");
    zeros(b, 4 + 14 + 2 + 2);
    b.extend(103_u32.to_le_bytes()); // sound event
    b.push(0);
    b.extend([10, 0, 16, 0]);
    zeros(b, 4 + 4 + 4 + 1);
    b.extend([3, 0, 6, 0]); // graphic ID, mirroring, editor flag
}

fn name(b: &mut Vec<u8>, s: &str) {
    b.extend([0x60, 0x0a]);
    b.extend((s.len() as u16).to_le_bytes());
    b.extend(s.as_bytes());
}

fn zeros(b: &mut Vec<u8>, n: usize) {
    b.resize(b.len() + n, 0);
}
