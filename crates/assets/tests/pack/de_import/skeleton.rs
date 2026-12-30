//! Wraps the synthetic numeric records in the real sequential DAT layout, so the
//! research table is read the way the installed file is: by table position.
//!
//! The loose records fill the terrain-restriction table, which readers skip as raw
//! bytes and the marker scanners still find. A valid environment, an empty roster
//! and a small research table follow.

const RESTRICTIONS: usize = 512;

fn name(b: &mut Vec<u8>, text: &str) {
    b.extend([0x60, 0x0a]);
    b.extend((text.len() as u16).to_le_bytes());
    b.extend(text.as_bytes());
}

fn zeros(b: &mut Vec<u8>, n: usize) {
    b.resize(b.len() + n, 0);
}

/// One research per `icons` entry, whose index is its gameplay ID.
pub(super) fn wrap(records: &[u8], icons: &[i16]) -> Vec<u8> {
    let columns = records
        .len()
        .div_ceil(RESTRICTIONS)
        .saturating_sub(8)
        .div_ceil(20);
    let mut b = b"VER 8.9\0".to_vec();
    b.extend((RESTRICTIONS as u16).to_le_bytes());
    b.extend((columns as u16).to_le_bytes());
    b.extend(records);
    b.resize(8 + 4 + RESTRICTIONS * (8 + columns * 20), 0);
    zeros(&mut b, 6); // colours, sounds and graphic slots, all empty
    zeros(&mut b, 24 + 19 * 6 + 2);
    for _ in 0..200 {
        zeros(&mut b, 8);
        name(&mut b, "");
        name(&mut b, "");
        zeros(&mut b, 28);
        name(&mut b, "");
        zeros(&mut b, 30 + 19 * 6 + 6 + 30 * 7 + 4);
    }
    zeros(&mut b, 63 + 8); // random maps and their runtime pointer
    zeros(&mut b, 4 + 4); // no effects, no shared unit headers
    b.extend(1_u16.to_le_bytes());
    b.push(0);
    name(&mut b, "Neutral");
    b.extend(0_u16.to_le_bytes());
    b.extend((-1_i16).to_le_bytes());
    b.extend((-1_i16).to_le_bytes());
    zeros(&mut b, 1); // icon set
    animals(&mut b);
    b.extend((icons.len() as u16).to_le_bytes());
    for &icon in icons {
        b.extend([0xff; 12]); // no prerequisites
        zeros(&mut b, 15 + 2); // costs and required count
        b.extend((-1_i16).to_le_bytes()); // civilisation
        zeros(&mut b, 2 + 8); // full-tech mode and language strings
        b.extend((-1_i16).to_le_bytes()); // effect
        zeros(&mut b, 2);
        b.extend(icon.to_le_bytes());
        zeros(&mut b, 8);
        name(&mut b, "TEST");
        b.push(0);
        b.extend(1_u16.to_le_bytes());
        b.extend(1_i16.to_le_bytes()); // researched at building 1
        zeros(&mut b, 2 + 1 + 4);
    }
    zeros(&mut b, 28 + 1 + 1 + 2 + 1 + 4); // empty connections graph
    b
}

/// The Gaia unit slots: one record per species, agreeing with the game rules
/// the importer holds the installation to.
fn animals(b: &mut Vec<u8>) {
    let species: std::collections::BTreeMap<u16, _> = aoe_core::AnimalKind::ALL
        .iter()
        .map(|kind| (kind.rules().native_id, kind.rules()))
        .collect();
    let slots = species.keys().last().map_or(0, |id| id + 1);
    b.extend(slots.to_le_bytes());
    for id in 0..slots {
        b.extend(i32::from(species.contains_key(&id)).to_le_bytes());
    }
    for (id, rules) in species {
        let mut base = [0_u8; 180];
        base[0] = 70;
        base[1..3].copy_from_slice(&id.to_le_bytes());
        base[11..13].copy_from_slice(&u16::from(rules.class).to_le_bytes());
        base[22..24].copy_from_slice(&rules.hp.to_le_bytes());
        base[24..28].copy_from_slice(&f32::from(rules.los_tiles).to_le_bytes());
        let decay = f32::from(rules.decay_milli) / 1000.0;
        base[81..85].copy_from_slice(&decay.to_le_bytes());
        // The first stored resource is food.
        base[138..142].copy_from_slice(&f32::from(rules.food).to_le_bytes());
        b.extend(base);
        name(b, "Synthetic animal");
        zeros(b, 4); // copy and base IDs
        b.extend((f32::from(rules.speed_milli) / 1000.0).to_le_bytes());
        zeros(b, 41 + 6 + 4 + 2 + 14 + 2 + 2); // movement, no tasks or armour
        for field in [1, 4, rules.attack, 0] {
            b.extend(field.to_le_bytes());
        }
        let reload = rules.attack_period_centiseconds as f32 / 100.0;
        zeros(b, 14);
        b.extend(reload.to_le_bytes());
        zeros(b, 62 + 18 + 2 + 97); // rest of combat, costs, no training
    }
}
