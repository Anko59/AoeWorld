use super::*;
use aoe_simulation::UnitTask;

#[test]
fn the_alarm_needs_real_work_and_counts_those_who_get_inside() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, content, at) = village(dir.path());
    world.seat_start_stewards();
    stand(&mut world, PlayerId(1), TileCoord::new(at.x, at.y + 24), 4);
    let mut source = game(&world, content);
    let mut marked = 0;
    for record in &mut source.world.units {
        if record.unit.kind == UnitKind::Villager {
            record.unit.task = if marked < 2 {
                UnitTask::Farming
            } else {
                UnitTask::Carrying
            };
            marked += 1;
        }
    }
    assert!(source.alarms().is_empty());
    for record in &mut source.world.units {
        if record.unit.kind == UnitKind::Villager {
            record.unit.task = UnitTask::Farming;
        }
    }
    let mut small = game(&world, content);
    let mut workers = 0;
    small.world.units.retain_mut(|record| {
        if record.unit.kind != UnitKind::Villager {
            return true;
        }
        record.unit.task = UnitTask::Gathering;
        workers += 1;
        workers <= 3
    });
    assert_eq!(small.alarms().len(), 1);
    let moments = source.moments(Kind::Alarm, 1, 1);
    assert_eq!(moments.len(), 1);
    for run in both_ways(dir.path(), "e4", &moments[0]) {
        let figures = run.figures;
        assert_eq!(figures["called"], 10.0);
        assert!(figures["sheltered"] > 0.0);
        assert!(figures["sheltered"] <= figures["called"]);
        assert!(figures.contains_key("repaired"));
        assert!(figures.contains_key("raiders_lost"));
    }
}
