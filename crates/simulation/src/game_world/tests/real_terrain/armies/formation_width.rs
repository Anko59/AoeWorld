//! How wide a moving group is across its direction of travel, tick by tick,
//! against the formation it was ordered into (#1935). A group is "in shape"
//! when the 5th-95th percentile spread across travel exceeds `COLUMN_TILES`.
use super::scene::{Cell, Scene, Shape};
use super::*;
use aoe_core::Formation;
use std::io::Write as _;

/// A file of bodies: no wider than this across travel counts as a column.
const COLUMN_TILES: f64 = 2.0;
/// Ticks over which the direction of travel is read.
const WINDOW: usize = 40;

#[derive(Default, Clone, Copy)]
struct Phase {
    ticks: u32,
    columns: u32,
    width: f64,
}

fn spread(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let (lo, hi) = (v.len() * 5 / 100, (v.len() * 95 / 100).min(v.len() - 1));
    v[hi] - v[lo]
}

/// Orders a mixed group and returns, for the open ground before the wall, the
/// wall's gap and the open ground after it: ticks, column ticks, mean width.
fn measure_width(shape: Shape, count: usize, formation: Formation) -> [Phase; 3] {
    let mut scene = Scene::new(Cell {
        shape,
        kind: UnitKind::General,
        count,
        general: false,
    });
    scene
        .fixture
        .world
        .issue_formation_move(
            PlayerId(0),
            &scene.soldiers,
            formation,
            scene.goal,
            false,
            false,
        )
        .unwrap();
    let mut phases = [Phase::default(); 3];
    let mut centres: Vec<(f64, f64)> = Vec::new();
    for _ in 0..12_000 {
        let w = &mut scene.fixture.world;
        w.advance();
        let pts: Vec<(f64, f64)> = scene
            .soldiers
            .iter()
            .filter_map(|id| w.unit(*id))
            .map(|u| {
                (
                    f64::from(u.position.x) / 1024.0,
                    f64::from(u.position.y) / 1024.0,
                )
            })
            .collect();
        let n = pts.len() as f64;
        let c = (
            pts.iter().map(|p| p.0).sum::<f64>() / n,
            pts.iter().map(|p| p.1).sum::<f64>() / n,
        );
        centres.push(c);
        if centres.len() <= WINDOW {
            continue;
        }
        let back = centres[centres.len() - 1 - WINDOW];
        let (dx, dy) = (c.0 - back.0, c.1 - back.1);
        let norm = dx.hypot(dy);
        if norm < 0.3 {
            continue;
        }
        let (ux, uy) = (dx / norm, dy / norm);
        let across = spread(
            pts.iter()
                .map(|p| (p.0 - c.0) * -uy + (p.1 - c.1) * ux)
                .collect(),
        );
        let which = match c.0 {
            ..110.0 => 0,
            110.0..190.0 => 1,
            _ => 2,
        };
        let p = &mut phases[which];
        p.ticks += 1;
        p.columns += u32::from(across <= COLUMN_TILES);
        p.width += across;
    }
    phases
}

/// Trees beside the route are not a narrow place: a block marching through
/// open woods keeps the shape it was ordered into (owner 12-13, #1935). Before
/// the fix 38% of a Line's march ticks were a column two tiles wide.
#[test]
fn a_block_keeps_its_shape_through_open_woods() {
    for formation in [Formation::Line, Formation::Box] {
        // Line: at most 5% of the march. Box (about 11 wide) still closes in
        // the densest cells; it was 15% before the fix, 10% is its bound now.
        let limit = if formation == Formation::Line { 20 } else { 10 };
        let phases = measure_width(Shape::Woods, 120, formation);
        let (ticks, columns) = phases
            .iter()
            .fold((0, 0), |(t, c), p| (t + p.ticks, c + p.columns));
        assert!(ticks > 1_000, "{formation:?} marched {ticks} ticks");
        assert!(
            columns * limit <= ticks,
            "{formation:?}: {columns} of {ticks} march ticks were a column"
        );
    }
}

#[test]
fn formation_width_survey() {
    let Ok(label) = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../.cache/armies/enabled"
    )) else {
        return;
    };
    for (shape, count, formation) in [
        (Shape::Forest, 40, Formation::Line),
        (Shape::Forest, 120, Formation::Line),
        (Shape::Forest, 120, Formation::Box),
        (Shape::Forest, 120, Formation::Staggered),
        (Shape::Pass, 120, Formation::Line),
        (Shape::Woods, 40, Formation::Line),
        (Shape::Woods, 120, Formation::Line),
        (Shape::Woods, 120, Formation::Box),
        (Shape::Woods, 120, Formation::Staggered),
    ] {
        let p = measure_width(shape, count, formation);
        let cell = |p: Phase| {
            format!(
                "{:>5} ticks {:>3}% column width {:>5.1}",
                p.ticks,
                p.columns * 100 / p.ticks.max(1),
                p.width / f64::from(p.ticks.max(1))
            )
        };
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../.cache/armies/width.txt"
            ))
            .unwrap();
        writeln!(
            out,
            "[{}] {shape:?} {count} {formation:?}: open[{}] gap[{}] after[{}]",
            label.trim(),
            cell(p[0]),
            cell(p[1]),
            cell(p[2])
        )
        .unwrap();
    }
}
