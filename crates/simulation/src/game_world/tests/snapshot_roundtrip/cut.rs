//! One place cut out of a saved game plays on without the rest of the world.
use super::*;
use aoe_core::{TileRect, WorldPosition};

fn at(tile: TileCoord) -> WorldPosition {
    WorldPosition::from_tile_center(tile).unwrap()
}

/// A village with its Steward, a group of soldiers half inside the place, and a far enemy.
fn game() -> (GameWorld, TileCoord, Vec<EntityId>) {
    let (mut world, start) = flat();
    let me = PlayerId(0);
    world.initialize_village(me, start).unwrap();
    world.set_diplomacy_ai_seats(&[me]);
    world.seat_start_stewards();
    let mut men = Vec::new();
    for (x, y) in [(18, 18), (19, 18), (60, 18), (61, 18)] {
        let tile = TileCoord::new(start.x + x, start.y + y);
        men.push(
            world
                .spawn_kind(me, crate::UnitKind::Militia, at(tile))
                .unwrap(),
        );
    }
    let far = at(TileCoord::new(start.x + 90, start.y + 18));
    let line = aoe_core::Formation::Line;
    world
        .issue_formation_move(me, &men, line, far, false, false)
        .unwrap();
    let enemy = at(TileCoord::new(start.x + 100, start.y + 40));
    world
        .spawn_kind(PlayerId(1), crate::UnitKind::Militia, enemy)
        .unwrap();
    for _ in 0..100 {
        world.advance();
    }
    (world, start, men)
}

fn place(start: TileCoord) -> TileRect {
    TileRect::new(
        TileCoord::new(start.x - 40, start.y - 40),
        TileCoord::new(start.x + 40, start.y + 40),
    )
}

#[test]
fn a_place_cut_out_of_a_save_plays_on_alone() {
    let (mut world, start, men) = game();
    let mut dead = Vec::new();
    for x in [20, 70] {
        let tile = TileCoord::new(start.x + x, start.y + 24);
        let deer = world.spawn_animal(crate::AnimalKind::Deer, at(tile));
        dead.push(deer.unwrap());
        assert!(world.strike_animal(dead[dead.len() - 1], men[0], 100));
    }
    let whole = world.snapshot([0; 32]).unwrap();
    let before = whole.players.iter().find(|p| p.player == PlayerId(0));
    let before = *before.unwrap();
    let meat = |save: &crate::WorldSnapshot| -> Vec<_> {
        save.carcasses.iter().map(|c| c.animal.id).collect()
    };
    assert!(dead.iter().all(|id| meat(&whole).contains(id)));
    let cut = whole.cut(place(start));
    let left: Vec<_> = cut.units.iter().map(|u| u.unit.id).collect();
    assert!(men[..2].iter().all(|id| left.contains(id)));
    assert!(!men[2..].iter().any(|id| left.contains(id)));
    assert!(meat(&cut).contains(&dead[0]) && !meat(&cut).contains(&dead[1]));
    assert_eq!(cut.formations.len(), 1);
    assert_eq!(cut.formations[0].members.len(), 2);
    assert!(cut.units.iter().all(|u| u.unit.player == PlayerId(0)));
    let after = cut.players.iter().find(|p| p.player == PlayerId(0));
    let after = after.unwrap();
    let kings = cut
        .units
        .iter()
        .filter(|r| r.unit.kind == crate::UnitKind::King)
        .count();
    assert_eq!(kings, 1);
    assert_eq!(after.population_used as usize + kings, cut.units.len());
    let room = |p: &crate::PlayerEconomy| p.population_cap.saturating_sub(p.population_used);
    assert_eq!(room(after), room(&before));
    // It is an ordinary save, and it plays the same twice.
    let play = || {
        let (mut again, _) = flat();
        let report = again.restore_snapshot(&cut, [0; 32], &|| false).unwrap();
        assert_eq!((report.formations, report.managers), (1, 1), "{report:?}");
        assert_eq!(report.units, cut.units.len());
        for _ in 0..200 {
            again.advance();
        }
        assert!(again.unit(men[0]).unwrap().moving);
        again.canonical_hash()
    };
    assert_eq!(play(), play());
}

#[test]
fn a_nudge_moves_everybody_by_a_hair_and_keeps_their_orders() {
    let (world, start, men) = game();
    let cut = world.snapshot([0; 32]).unwrap().cut(place(start));
    let mut other = cut.clone();
    let mut n = 0;
    other.nudge(|| {
        n += 77;
        [n, -n]
    });
    let mut moved = 0;
    for (one, two) in cut.units.iter().zip(&other.units) {
        let (a, b) = (one.unit.position, two.unit.position);
        assert_eq!(a.tile_floor(), b.tile_floor());
        assert!((a.x - b.x).abs() <= 128 && (a.y - b.y).abs() <= 128);
        moved += usize::from(a != b);
        assert_eq!((&one.gather, one.move_to), (&two.gather, two.move_to));
    }
    assert!(moved > 2);
    let (mut again, _) = flat();
    let report = again.restore_snapshot(&other, [0; 32], &|| false).unwrap();
    assert_eq!(report.formations, 1, "{report:?}");
    assert!(again.unit(men[0]).unwrap().moving);
}
