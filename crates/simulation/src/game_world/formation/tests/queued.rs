use super::*;

#[test]
fn a_paced_front_member_cannot_spend_catch_up_credit_to_race_the_anchor() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let start = WorldPosition::new(100 * 1024 + 512, 100 * 1024 + 512);
    let id = w.spawn_militia(PlayerId(0), start).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &[id],
        Formation::Line,
        WorldPosition::new(180 * 1024 + 512, start.y),
        false,
        true,
    )
    .unwrap();
    w.issue_formation_pace(PlayerId(0), id, Some((15, 1)))
        .unwrap();
    for _ in 0..10 {
        w.advance();
    }
    let index = w.lookup[&id];
    let old = w.unit(id).unwrap().position;
    let ahead = WorldPosition::new(old.x + 4096, old.y);
    w.collisions.relocate(id, old.tile_floor(), ahead, false);
    w.units[index].state.position = ahead;
    let group = w.formations.get_mut(&id).unwrap();
    group.members[0].progress = group.progress + 4096;
    group.members[0].following_corridor = true;
    let motion = w.formation_motion(index).unwrap();
    assert!(
        motion.budget <= 15,
        "an ahead body respects the ordinary pace: {motion:?}"
    );
}
