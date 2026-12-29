use super::*;
use aoe_core::{Seed, WorldConfig};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(192, 192, Seed(21)).unwrap()).unwrap()
}

/// Soldiers who come back together march on in the shape their army had, and
/// two armies of different shapes never merge into one.
#[test]
fn regrouped_soldiers_keep_the_formation_the_player_chose() {
    let mut w = world();
    let player = PlayerId(0);
    let forms = [Formation::Staggered, Formation::Flank];
    let marker = w.shared_waypoint(at(116, 40), true);
    let mut ready = Vec::new();
    for x in 0..8 {
        let id = w.spawn_militia(player, at(33 + x, 40)).unwrap();
        let mut resume = Resume::new(at(116, 36 + x), marker);
        resume.form = forms[x as usize % 2];
        ready.push((id, resume));
    }
    w.resume_marches(ready.clone(), &mut Vec::new());
    assert_eq!(w.route_metrics.reformed_groups, 2);
    for (id, resume) in ready {
        assert_eq!(w.formation(id), Some(resume.form));
    }
    // A member that leaves its army remembers the shape.
    let ids: Vec<_> = (0..6)
        .map(|n| w.spawn_militia(player, at(40 + n, 80)).unwrap())
        .collect();
    w.issue_formation_move(player, &ids, Formation::Flank, at(150, 80), false, true)
        .unwrap();
    assert_eq!(
        w.offensive_continuation(ids[2]).unwrap().form,
        Formation::Flank
    );
}
