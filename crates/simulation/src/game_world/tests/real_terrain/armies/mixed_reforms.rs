//! Measure against the ordered Line, including through the squeeze where
//! filing is expected. Final placement alone can hide a split army (#1669).
use super::scene::{Cell, Scene, Shape};
use super::*;

#[derive(Default, Debug)]
struct Samples {
    bodies: u64,
    within_two: u64,
    sum_error: u64,
    worst: u64,
}

impl Samples {
    fn record(&mut self, pos: WorldPosition, slot: WorldPosition) {
        let dx = i64::from(pos.x - slot.x);
        let dy = i64::from(pos.y - slot.y);
        let error = (dx * dx + dy * dy).isqrt() as u64;
        self.bodies += 1;
        self.within_two += u64::from(error <= 2048);
        self.sum_error += error;
        self.worst = self.worst.max(error);
    }
}

fn march(shape: Shape, unseen: bool) -> [Samples; 4] {
    let mut scene = Scene::new(Cell {
        shape,
        kind: UnitKind::General,
        count: 40,
        general: false,
    });
    if unseen {
        scene.fixture.world.set_human_seats(&[PlayerId(1)]);
    }
    scene.order().unwrap();
    let w = &mut scene.fixture.world;
    let mut phases = [
        Samples::default(),
        Samples::default(),
        Samples::default(),
        Samples::default(),
    ];
    for tick in 1..=18_000 {
        w.advance();
        if tick % 50 != 0 {
            continue;
        }
        let anchor = w.formation_anchor(scene.soldiers[0]).unwrap();
        let phase = match anchor.x / 1024 {
            ..110 => 0,
            // The woods continue to x=46*6+3+2, well past the other gaps.
            110..282 if shape == Shape::Woods => 1,
            110..190 => 1,
            _ => 2,
        };
        let settled = scene.soldiers.iter().all(|&id| {
            let u = w.unit(id).unwrap();
            !u.moving && !u.planning
        });
        if anchor == scene.goal && !settled {
            continue;
        }
        for &id in &scene.soldiers {
            let pos = w.unit(id).unwrap().position;
            let slot = w.formation_slot(id).unwrap();
            if settled && anchor == scene.goal {
                phases[3].record(pos, slot);
            } else {
                phases[phase].record(pos, slot);
            }
        }
        if settled && anchor == scene.goal {
            break;
        }
    }
    phases
}

#[test]
fn mixed_reforms_after_terrain() {
    for unseen in [false, true] {
        for shape in [Shape::River, Shape::Forest, Shape::Pass, Shape::Woods] {
            let [before, gap, after, end] = march(shape, unseen);
            let good = before.bodies > 0
                && gap.bodies > 0
                && after.bodies > 0
                && after.within_two * 2 > after.bodies
                && after.sum_error < after.bodies * 5 * 1024
                && end.bodies == 40
                && end.worst == 0;
            assert!(
                good,
                "{shape:?} unseen={unseen} {before:?} {gap:?} {after:?} {end:?}"
            );
            if shape == Shape::Woods {
                assert!(
                    gap.within_two * 3 > gap.bodies && gap.worst < 20 * 1024,
                    "{gap:?}"
                );
            }
        }
    }
}
