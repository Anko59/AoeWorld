//! An order that goes away without a walk to end leaves nobody "Moving" for
//! good: the villager rests, and a Steward employs them again. Each one here
//! was a Steward's and was taken by hand, which hides them from the watchdog.
use super::*;

/// A realm whose only villager works for its Steward.
fn employed() -> (GameWorld, EntityId, EntityId) {
    let (mut w, steward, workers, _) = wood_realm(1);
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let id = workers[0];
    for _ in 0..800 {
        if w.steward_controller(id) == Some(steward) {
            return (w, steward, id);
        }
        w.advance();
    }
    panic!("the Steward never employed the villager");
}

/// Sends the villager to `to` by hand and stops the clock as they reach it.
fn walk_by_hand(w: &mut GameWorld, id: EntityId, to: TileCoord) {
    w.issue_move(id, position(to)).unwrap();
    assert_eq!(w.steward_controller(id), None, "taken by hand");
    for _ in 0..2_000 {
        if w.unit(id).unwrap().position.tile_floor() == to {
            return;
        }
        w.advance();
    }
    panic!("the villager never reached {to:?}");
}

fn assert_employed_again(w: &mut GameWorld, id: EntityId, steward: EntityId) {
    advance(w, 20 * 40);
    let u = w.unit(id).unwrap();
    assert_eq!(
        w.steward_controller(id),
        Some(steward),
        "left {:?}, moving {}",
        u.task,
        u.moving
    );
}

/// Where a House fits near the villager.
fn house_site(w: &GameWorld, near: TileCoord) -> TileCoord {
    (2_i32..20)
        .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))))
        .map(|(x, y)| TileCoord::new(near.x + x, near.y + y))
        .find(|&at| {
            w.validate_building_placement(PlayerId(0), BuildingKind::House, at)
                .is_ok()
        })
        .expect("room for a House")
}

/// A House ordered over the villager, with a builder touching its wall: a step to walk first
/// would leave the villager time to find work and go by themselves.
fn house_over(w: &mut GameWorld, site: TileCoord) -> EntityId {
    let mut edge = position(TileCoord::new(site.x - 1, site.y));
    edge.x = site.x * 1024 - UnitKind::Villager.collision_radius() - 8;
    let builder = w.spawn_villager(PlayerId(0), edge).unwrap();
    reserves(w, 30_000, 1_000, 30_000, 30_000);
    let house = w
        .issue_build(PlayerId(0), &[builder], BuildingKind::House, site, false)
        .unwrap();
    reserves(w, 30_000, 0, 30_000, 30_000);
    house
}

#[test]
fn a_villager_stepping_off_a_cancelled_foundation_works_again() {
    let (mut w, steward, id) = employed();
    let site = house_site(&w, w.unit(id).unwrap().position.tile_floor());
    walk_by_hand(&mut w, id, site);
    w.issue_stop(PlayerId(0), id).unwrap();
    let house = house_over(&mut w, site);
    let stepping = (0..40).any(|_| {
        w.advance();
        let u = w.unit(id).unwrap();
        u.task == UnitTask::Moving && u.moving && w.movement_order(id).is_none()
    });
    assert!(stepping, "they step off the foundation");
    w.issue_delete(PlayerId(0), &[house]).unwrap();
    assert_employed_again(&mut w, id, steward);
}
