use super::*;

const PLAYER: PlayerId = PlayerId(0);

fn center(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Four soldiers at rest on the four places of a tile.
fn stand(w: &mut GameWorld, x: i32, y: i32) -> [EntityId; 4] {
    [(256, 256), (768, 256), (256, 768), (768, 768)].map(|(dx, dy)| {
        let place = WorldPosition::new(x * 1024 + dx, y * 1024 + dy);
        w.spawn_militia(PLAYER, place).unwrap()
    })
}

/// Sixteen pairs of soldiers on their way to one goal, which a crowd then
/// fills. Four of the last army stand in that crowd themselves, at rest.
fn crowded_goal() -> (GameWorld, Vec<EntityId>) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let mut armies = Vec::new();
    for n in 0..16 {
        let y = 100 + 2 * n;
        armies.push(vec![
            w.spawn_militia(PLAYER, center(40, y)).unwrap(),
            w.spawn_militia(PLAYER, center(41, y)).unwrap(),
        ]);
    }
    let guests = stand(&mut w, 137, 128);
    let mut last = guests.to_vec();
    last.push(w.spawn_militia(PLAYER, center(60, 128)).unwrap());
    armies.push(last);
    let goal = center(128, 128);
    let mut leaders = Vec::new();
    for ids in &armies {
        w.issue_formation_move(PLAYER, ids, Formation::Line, goal, false, false)
            .unwrap();
        leaders.push(w.units[w.lookup[&ids[0]]].formation.unwrap());
    }
    for id in guests {
        let index = w.lookup[&id];
        w.units[index].state.moving = false;
        let group = w.formations.get_mut(&leaders[16]).unwrap();
        let at = group.member_index(id).unwrap();
        group.members[at].arrived = true;
    }
    for y in 116..141 {
        for x in 116..141 {
            if (x, y) != (137, 128) {
                stand(&mut w, x, y);
            }
        }
    }
    (w, leaders)
}

fn goals(w: &GameWorld, leader: EntityId) -> Vec<WorldPosition> {
    let group = &w.formations[&leader];
    group.members.iter().map(|m| m.goal).collect()
}

fn work(w: &GameWorld) -> u64 {
    w.route_scheduler_stats().metrics.group_collision_work
}

#[test]
fn armies_at_one_filled_goal_look_over_its_ground_once() {
    let (mut shared, leaders) = crowded_goal();
    let (mut alone, _) = crowded_goal();
    let start = [work(&shared), work(&alone)];
    let mut grounds = Grounds::default();
    for &leader in &leaders {
        let before = goals(&shared, leader);
        shared.renew_taken_places(leader, &mut grounds);
        alone.renew_taken_places(leader, &mut Grounds::default());
        let places = goals(&shared, leader);
        assert_eq!(places, goals(&alone, leader));
        assert_ne!(places, before, "fixture: no place was taken");
    }
    // Its own comrades at rest do not keep the last army from their tile.
    let guest = goals(&shared, leaders[16])[4];
    assert_eq!(guest.tile_floor(), TileCoord::new(137, 128));
    let together = work(&shared) - start[0];
    let each = work(&alone) - start[1];
    // Before dense ranks 41,595 together and 504,866 alone: an army that looks
    // for ranks first no longer looks over all of the ground by itself.
    assert!(together < 25_000, "{together} together, {each} alone");
    assert!(together * 3 < each * 2, "{together} together, {each} alone");
}

#[test]
fn full_tiles_are_passed_over_except_by_the_army_on_them() {
    let (own, other) = (EntityId(3), EntityId(8));
    let mut full = Full::default();
    for at in [4, 0, 1, 2, 5] {
        full.close(at, if at == 1 { vec![own] } else { Vec::new() });
    }
    assert_eq!(full.open_from(Some(other), 0), 3);
    assert_eq!(full.open_from(Some(own), 0), 1);
    assert_eq!(full.open_from(Some(own), 2), 3);
    assert_eq!(full.open_from(None, 4), 6);
    assert_eq!(full.open_from(None, 9), 9);
}
