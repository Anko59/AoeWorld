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

#[wasm_bindgen_test]
fn fractional_pointer_reaches_every_intersecting_backing_pixel() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let point = ScreenPoint { x: 800.5, y: 450.5 };
        for x in 793..=807 {
            for y in 443..=457 {
                let left = f64::from(x);
                let top = f64::from(y);
                let dx = (left - point.x)
                    .max(point.x - (left + 1.0).next_down())
                    .max(0.0);
                let dy = (top - point.y)
                    .max(point.y - (top + 1.0).next_down())
                    .max(0.0);
                if dx == 0.0 && dy == 0.0 {
                    continue;
                }
                let mut search = Search {
                    point,
                    scale: [scale; 2],
                    best: None,
                };
                search.offer(Target::Unit(EntityId(1), false), |p| {
                    p.x.floor() == left && p.y.floor() == top
                });
                assert_eq!(
                    search.best.is_some(),
                    dx.hypot(dy) <= RADIUS * scale,
                    "{scale}: {x}, {y}"
                );
            }
        }
    }
}
