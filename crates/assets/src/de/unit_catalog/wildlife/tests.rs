use super::{Graphic, number, own_carcass};
use crate::dat::de_survey::graphics::{Animation, Part};
use aoe_core::AnimalKind;

#[test]
fn native_speed_and_half_cent_decay_are_exact_and_bad_fields_fail() {
    assert_eq!(number(0.737, 1000.0).unwrap(), 737);
    assert_eq!(number(0.125, 1000.0).unwrap(), 125);
    for value in [f32::INFINITY, f32::NAN, -1.0, 0.1255, 66.0] {
        assert!(number(value, 1000.0).is_err());
    }
}

fn drawn(file: &str) -> Graphic {
    Graphic {
        parts: vec![Part {
            animation: Animation {
                file: file.to_owned(),
                sprite: 1,
                frames: 30,
                angles: 16,
                seconds: 1.0,
                replay_delay: 0.0,
            },
            graphic: 0,
            x: 0,
            y: 0,
            layer: 0,
        }],
        particles: Vec::new(),
    }
}

#[test]
fn an_animal_lies_as_its_own_species_wherever_the_install_draws_it() {
    let graphics = [
        (1, drawn("fowl_death_x1")),
        (2, drawn("fowl_decay_x1")),
        (3, drawn("beast_deathA_x1")),
    ]
    .into_iter()
    .collect();
    let chicken = AnimalKind::ChickenA.rules().native_id as i16;
    let body = |unit, dying, installed| own_carcass(&graphics, unit, dying, |_| installed);
    assert_eq!(body(chicken, 1, true), Some(2));
    // Without its own art the data's corpse stands.
    assert_eq!(body(chicken, 1, false), None);
    assert_eq!(body(chicken, 3, true), None);
    assert_eq!(body(chicken, 2, true), None);
    // Soldiers keep the data's corpse.
    assert_eq!(body(74, 1, true), None);
}
