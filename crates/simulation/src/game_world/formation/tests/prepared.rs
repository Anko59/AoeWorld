//! What a worker leaves out when the answer needs no march.
use super::*;

#[test]
fn an_order_the_army_already_follows_is_prepared_without_a_new_march() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let player = PlayerId(0);
    let ids: Vec<_> = (0..20)
        .map(|n| {
            w.spawn_kind(player, UnitKind::Militia, at(40 + n % 5, 40 + n / 5))
                .unwrap()
        })
        .collect();
    for attack_move in [false, true] {
        let goal = at(120, 40);
        let marches = |w: &GameWorld, destination, form| {
            let request = FormationMoveRequest {
                player,
                ids: &ids,
                form,
                destination,
                queued: false,
                attack_move,
            };
            let prepared = w.prepare_formation_moves(&[Some(request)]).remove(0);
            prepared.unwrap().leg.is_some()
        };
        assert!(marches(&w, goal, Formation::Line));
        w.issue_formation_move(player, &ids, Formation::Line, goal, false, attack_move)
            .unwrap();
        assert!(!marches(&w, goal, Formation::Line), "the same order again");
        assert!(marches(&w, at(120, 90), Formation::Line), "another goal");
        assert!(marches(&w, goal, Formation::Staggered), "another form");
    }
}
