//! How wide a moving group is across its direction of travel, tick by tick,
//! against the formation it was ordered into (#1935). A group is "in shape"
//! when the 5th-95th percentile spread across travel exceeds `COLUMN_TILES`.
use super::march::run_cell;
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
/// the fix a Line was a column two tiles wide for 38% of its first phase and
/// 21% of the whole march; it is now about 0% of the first phase and under 10%
/// of the march. A Box is not asserted: it is in a column about 15% of the
/// march with or without the fix.
#[test]
fn a_block_keeps_its_shape_through_open_woods() {
    let phases = measure_width(Shape::Woods, 120, Formation::Line);
    let (ticks, columns) = phases
        .iter()
        .fold((0, 0), |(t, c), p| (t + p.ticks, c + p.columns));
    assert!(ticks > 1_000, "a Line marched {ticks} ticks");
    assert!(
        columns * 10 <= ticks,
        "{columns} of {ticks} march ticks were a column"
    );
    let open = phases[0];
    assert!(
        open.ticks > 500,
        "the open phase lasted {} ticks",
        open.ticks
    );
    assert!(
        open.columns * 33 <= open.ticks,
        "{} of {} open ticks were a column",
        open.columns,
        open.ticks
    );
    let mean = open.width / f64::from(open.ticks);
    // Dense ranks four times as wide as deep: 22 files half a tile apart.
    assert!(mean >= 10.0, "a Line 120 strong was {mean:.1} tiles wide");
}

/// A wall that matters can be thinner than the room samples are far apart: a
/// 120 Line narrows before a wall one tile thick (or four deep, off the
/// sample grid) with a three-tile gate, and every member gets through.
#[test]
fn a_wide_block_narrows_for_a_thin_gate_and_passes() {
    for shape in [Shape::Gate1, Shape::Gate4] {
        let mut scene = Scene::new(Cell {
            shape,
            kind: UnitKind::Champion,
            count: 120,
            general: false,
        });
        scene.order().unwrap();
        let lead = scene.soldiers[0];
        let mut files = None;
        for _ in 0..12_000 {
            scene.fixture.world.advance();
            // Eight tiles before the wall the block is in file already.
            if scene.fixture.world.unit(lead).unwrap().position.x >= 142 * 1024 {
                let probe = scene.fixture.world.group_density_probe(lead);
                files = probe
                    .strip_prefix("files=")
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|n| n.parse::<usize>().ok());
                break;
            }
        }
        let files = files.expect("the block reached the wall");
        assert!(files < 60, "{shape:?}: {files} files before the gate");
    }
    for shape in [Shape::Gate1, Shape::Gate4] {
        let row = run_cell(
            Cell {
                shape,
                kind: UnitKind::Champion,
                count: 120,
                general: false,
            },
            600,
        );
        assert_eq!(row.arrived, row.total, "{shape:?}: {}", row.diagnosis);
        assert_eq!(
            row.stuck + row.idle_short,
            0,
            "{shape:?}: {}",
            row.diagnosis
        );
    }
}

/// Rams and cavalry have bodies wider than a tile: the file count for a
/// one-tile pass must never be zero (it divided a block into no files).
#[test]
fn a_mixed_army_with_rams_and_cavalry_enters_a_one_tile_pass() {
    let row = run_cell(
        Cell {
            shape: Shape::Pass,
            kind: UnitKind::General,
            count: 40,
            general: false,
        },
        600,
    );
    assert_eq!(row.arrived, row.total, "{}", row.diagnosis);
}

/// By hand: `make test-native-focused
/// AOE_NATIVE_TEST_PACKAGE=aoe-simulation AOE_NATIVE_TEST_FILTER=formation_width_survey`
/// under nextest `--run-ignored only`; the table lands in `.cache/armies/width.txt`.
#[test]
#[ignore = "an on-demand measurement; writes .cache/armies/width.txt"]
fn formation_width_survey() {
    let label = "survey";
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
