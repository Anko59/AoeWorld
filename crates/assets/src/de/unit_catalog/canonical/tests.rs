use super::*;
use crate::dat::de_survey::graphics::{Animation, Part};

fn selected(sprite: u32) -> Selected {
    Selected {
        unit: 539,
        icon: 42,
        pose: 121,
        graphic: sprite as i16,
        sprite,
        file: format!("dat_{sprite}"),
        frames: 2,
        angles: 1,
        cells: 2,
        seconds: 0.1,
        replay: 0.0,
        terminal: false,
        particle: None,
        parts: vec![Part {
            graphic: sprite as i16,
            x: 0,
            y: 0,
            layer: 20,
            animation: Animation {
                file: "native_ship_x1".into(),
                sprite: sprite as i32,
                frames: 2,
                angles: 1,
                seconds: 0.1,
                replay_delay: 0.0,
            },
        }],
    }
}

#[test]
fn exact_native_recipes_share_storage_without_changing_bindings_or_cells() {
    let mut alias = selected(20);
    alias.unit = 545;
    alias.pose = 125;
    alias.terminal = true;
    let mut records = vec![selected(10), alias];
    apply(&mut records).unwrap();
    assert_eq!(
        (records[1].sprite, records[1].file.as_str()),
        (10, "dat_10")
    );
    assert_eq!(
        (records[1].unit, records[1].pose, records[1].cells),
        (545, 125, 2)
    );
    assert_eq!(records[1].parts[0].graphic, 20);
    assert!(records[1].terminal);
}

#[test]
fn stream_groups_isolate_species_and_share_only_the_common_clips() {
    let clip = |unit, sprite| Selected {
        unit,
        ..selected(sprite)
    };
    let groups = super::super::wildlife::groups(&[
        clip(65, 1),
        clip(65, 2),
        clip(65, 3),
        clip(1019, 3),
        clip(1019, 4),
        clip(83, 5),
    ]);
    assert_eq!(groups[&1], groups[&2]);
    assert_ne!(groups[&1], groups[&4]);
    assert_ne!(groups[&1], groups[&3]);
    assert_ne!(groups[&4], groups[&3]);
    assert!(!groups.contains_key(&5));
}
