use super::*;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, ScreenPoint, WorldPosition};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn crossing_two_strips_keeps_the_interpolated_actor_once_until_departure() {
    let pose = |x: i32, y: i32| Sample {
        tick: 0,
        position: WorldPosition::new(x * FIXED_SUBUNITS_PER_TILE, y * FIXED_SUBUNITS_PER_TILE),
        travel: 0.,
    };
    let mut tracks = Motion::default();
    let near = pose(16, 15);
    let far = pose(16, 17);
    let old = span(&VecDeque::from([near]));
    let both = span(&VecDeque::from([near, far]));
    let new = span(&VecDeque::from([far]));
    assert_eq!(both, Some((-1, 0, 3, 4)));
    let region = both.unwrap();
    let id = EntityId(5);
    let other = EntityId(2);
    tracks.replace(id, None, old);
    assert!(tracks.candidates(new.unwrap()).is_empty());
    tracks.replace(id, old, both);
    assert_eq!(tracks.candidates(new.unwrap()), [id]);
    tracks.replace(other, None, new);
    assert_eq!(tracks.candidates(region), [other, id]);
    tracks.replace(id, both, new);
    assert!(tracks.candidates(old.unwrap()).is_empty());
    tracks.replace(other, new, None);
    assert_eq!(tracks.candidates(region), [id]);
    tracks.replace(id, new, None);
    assert!(tracks.candidates(region).is_empty());
}

#[wasm_bindgen_test]
fn screen_edges_include_pixels_overlapping_both_height_extremes_and_the_pan_destination() {
    let camera = Camera {
        center: [102., 150.],
        viewport: [1040., 720.],
        zoom: 1.5,
        focus_elevation_meters: 100.,
    };
    let shift = |height| camera.world_to_screen_at_height(camera.center, height).y - 360.;
    let reach = [200., 120.];
    let lead = [240., 192.];
    let (a, b, c, d) =
        screen(camera, Some(lead), reach, Some((shift(-120.), shift(800.)))).unwrap();
    let included =
        |p: [f64; 2]| (a..=b).contains(&band(diagonal(p))) && (c..=d).contains(&row(p[0] + p[1]));
    for x in [-300., 1340.] {
        for y in [-180., 900.] {
            for z in [-120., 800.] {
                assert!(included(
                    camera.screen_to_world_at_height(ScreenPoint { x, y }, z)
                ));
            }
        }
    }
    assert!(included(lead));
    assert!(!included([3200., 3200.]));
    assert!(screen(Camera { zoom: 0., ..camera }, None, reach, None).is_none());
}
