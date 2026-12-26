use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn an_explicit_refresh_sends_every_panel_and_restarts_the_offsets() {
    let mut village = village::Village::default();
    let all = Refresh {
        actors: true,
        markers: true,
    };
    assert_eq!(refresh(&mut village, 250., 16.), all);
    assert_eq!(
        refresh(&mut village, 500., 16.),
        Refresh {
            actors: true,
            ..Refresh::default()
        }
    );
    assert_eq!(
        refresh(&mut village, 625., 16.),
        Refresh {
            markers: true,
            ..Refresh::default()
        }
    );
    assert_eq!(refresh(&mut village, 667., 16.), Refresh::default());
    village.last_hud = f64::NEG_INFINITY;
    assert_eq!(refresh(&mut village, 670., 16.), all);
    assert_eq!(refresh(&mut village, 750., 16.), Refresh::default());
    assert_eq!(
        refresh(&mut village, 920., 16.),
        Refresh {
            actors: true,
            ..Refresh::default()
        }
    );
    assert_eq!(refresh(&mut village, 1_500., 16.), all);
}

#[wasm_bindgen_test]
fn slow_frames_never_starve_the_map() {
    let mut village = village::Village::default();
    for frame in 1..=12 {
        let due = refresh(&mut village, f64::from(frame) * 250., 250.);
        assert!(due.actors);
        if frame > 2 {
            assert!(due.markers);
        }
    }
}

#[wasm_bindgen_test]
fn only_long_work_or_a_long_wait_pauses_the_drawing() {
    // One and two missed beats of a 40 Hz screen, with an ordinary callback.
    assert_eq!(yield_after(15., 50.), 0);
    assert_eq!(yield_after(15., 75.1), 0);
    assert_eq!(yield_after(15., 100.), 16);
    assert_eq!(yield_after(15., 400.), 50);
    assert_eq!(yield_after(50., 50.), 16);
    assert_eq!(yield_after(2_000., 25.), 100);
}
