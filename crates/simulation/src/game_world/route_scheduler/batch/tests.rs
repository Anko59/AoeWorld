use super::*;
use crate::game_world::route_scheduler::ROUTE_SLICE_WORK;
use aoe_core::{TileCoord, WorldConfig, WorldPosition};

#[test]
fn a_thousand_seats_give_each_waiting_route_its_whole_slice() {
    // At 1,000 waiting seats, splitting u32::MAX left the first seat
    // 4,294,967 work. Even 66 near searches could not each get 65,536.
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    // Route admission needs all thousand shares, but no sight discs or
    // pairwise introductions between the thousand scouts at the same spot.
    world.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 10)).unwrap();
    let mut players = Vec::new();
    for seat in 0..1_000 {
        let player = PlayerId(seat);
        let mut ids = Vec::new();
        for n in 0..if seat == 0 { 67 } else { 1 } {
            let id = world.spawn_unit(player, at(10)).unwrap();
            let index = world.lookup[&id];
            let unit = &mut world.units[index];
            let destination = at(if n == 66 { 110 } else { 20 });
            unit.order = Some(MovementOrder {
                origin: at(10),
                waypoint: at(10),
                destination,
                target_tile: destination.tile_floor(),
                segment_length: 1,
                travelled: 1,
                speed_carry: 0,
            });
            unit.state.planning = true;
            unit.fast_route_tried = true;
            ids.push(id);
        }
        players.push((player, ids));
    }
    let mut budget = world.planning_budget.take();
    let (searches, _) = world.prepare_round(&players, &mut budget);
    assert_eq!(searches.len(), 1_066);
    assert_eq!(searches.iter().filter(|s| s.far).count(), 1);
    assert!(searches.iter().all(|s| s.fair_charge() == ROUTE_SLICE_WORK));
    assert_eq!(budget, None);
}
