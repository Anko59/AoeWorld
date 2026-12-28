use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn distance_precedes_unit_carcass_tree_priority_at_double_density() {
    let mut search = Search {
        point: ScreenPoint { x: 0.0, y: 0.0 },
        scale: [2.0; 2],
        best: None,
    };
    let tree = Target::Tree(7);
    let animal = Target::Animal(EntityId(8));
    let unit = Target::Unit(EntityId(9), false);
    search.offer(tree, |p| p.x == 6.0 && p.y == 1.0);
    assert_eq!(search.best, None);
    for target in [tree, animal, unit] {
        search.offer(target, |p| p.x == 6.0);
        assert_eq!(search.best, Some((9.0, target)));
    }
    search.offer(animal, |p| p.y == -6.0);
    assert_eq!(search.best, Some((9.0, unit)));
    search.offer(tree, |p| p.y == -4.0);
    assert_eq!(search.best, Some((4.0, tree)));
}

#[wasm_bindgen_test]
fn fractional_backing_pixels_include_the_screen_radius() {
    let mut search = Search {
        point: ScreenPoint {
            x: 796.25,
            y: 450.0,
        },
        scale: [1.25; 2],
        best: None,
    };
    let unit = Target::Unit(EntityId(1), false);
    search.offer(unit, |p| p.x > 800.0);
    assert_eq!(search.best, None);
    search.offer(unit, |p| p.x >= 800.0);
    assert_eq!(search.best, Some((9.0, unit)));
}

#[wasm_bindgen_test]
fn fractional_radius_keeps_interior_diagonal_pixels() {
    let mut search = Search {
        point: ScreenPoint { x: 800.0, y: 450.0 },
        scale: [1.25; 2],
        best: None,
    };
    let unit = Target::Unit(EntityId(1), false);
    search.offer(unit, |p| {
        (803.0..804.0).contains(&p.x) && (452.0..453.0).contains(&p.y)
    });
    assert_eq!(search.best.map(|(_, target)| target), Some(unit));
}
