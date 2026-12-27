use super::*;
mod parking;
mod places;
mod prepared;
mod wood_slot;

/// The anchor's first small steps leave many short pieces behind (#999).
#[test]
fn a_member_who_stood_through_the_first_small_steps_is_found_on_the_road() {
    let small = (0..10).map(|n| WorldPosition::new(160_000 - 30 * n, 124_000));
    let far = WorldPosition::new(159_730, 154_000);
    let turn = WorldPosition::new(140_000, 154_000);
    let path = path::Path::new(small.chain([far, turn]), Default::default());
    let mut cursor = 0;
    let along = path.project(WorldPosition::new(160_500, 144_000), &mut cursor);
    assert_eq!((along, cursor), (270 + 20_000, 9));
    // From the long piece the next one counts, as before.
    let along = path.project(WorldPosition::new(150_000, 154_100), &mut cursor);
    assert_eq!((along, cursor), (270 + 30_000 + 9_730, 10));
}

/// A road that comes back past itself must not be cut short.
#[test]
fn a_member_never_jumps_to_a_far_leg_that_passes_beside_him() {
    let points = [(0, 0), (8, 0), (8, 8), (0, 8), (0, 1)];
    let points = points.map(|(x, y)| WorldPosition::new(x * 1024, y * 1024));
    let path = path::Path::new(points, Default::default());
    let mut cursor = 0;
    path.project(WorldPosition::new(100, 900), &mut cursor);
    assert_eq!(cursor, 0);
}

#[test]
fn a_detached_member_rejoining_without_displacement_wakes_acquisition() {
    let build = |sleep| {
        let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
        w.set_work_sleep(sleep);
        let at = WorldPosition::new(100 * 1024, 100 * 1024);
        let id = w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &[id],
            Formation::Line,
            WorldPosition::new(125 * 1024, at.y),
            false,
            true,
        )
        .unwrap();
        // A detached member finished an intermediate route and is idle until
        // the normal rejoin pass restores the remaining group march.
        w.formations.get_mut(&id).unwrap().members[0].detached = true;
        let index = w.lookup[&id];
        w.units[index].order = None;
        w.units[index].state.moving = false;
        w.units[index].state.planning = false;
        w.units[index].state.task = UnitTask::Idle;
        w.active_movers.remove(id);
        w.advance_combat(&mut Vec::new());
        (w, id)
    };
    let (mut on, id) = build(true);
    let (mut off, _) = build(false);
    assert_eq!(on.canonical_hash(), off.canonical_hash());
    let position = on.unit(id).unwrap().position;
    for w in [&mut on, &mut off] {
        w.rejoin_detached_members();
        assert_eq!(w.unit(id).unwrap().position, position);
        assert!(w.unit(id).unwrap().moving);
        w.advance_combat(&mut Vec::new());
    }
    assert_eq!(on.canonical_hash(), off.canonical_hash());
}

impl GameWorld {
    pub(crate) fn group_density_probe(&self, id: EntityId) -> String {
        let Some(leader) = self.units[self.lookup[&id]].formation else {
            return "not admitted".to_owned();
        };
        let group = &self.formations[&leader];
        let member = &group.members[group.member_index(id).unwrap()];
        format!(
            "files={} anchor={:?} progress={} width={} member={member:?}",
            group.packing_files, group.anchor, group.progress, group.half_width
        )
    }
}

#[test]
fn a_reserved_recovery_endpoint_cannot_release_a_formation_member() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = WorldPosition::new(100 * 1024, 100 * 1024);
    let leader = w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap();
    let follower = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Militia,
            WorldPosition::new(at.x - 1024, at.y),
        )
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &[leader, follower],
        Formation::Line,
        WorldPosition::new(150 * 1024, at.y),
        false,
        false,
    )
    .unwrap();
    let index = w.lookup[&follower];
    let recovery = WorldPosition::new(at.x + 3 * 1024, at.y);
    let blocker = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Villager,
            WorldPosition::new(at.x + 10 * 1024, at.y),
        )
        .unwrap();
    w.issue_move(blocker, recovery).unwrap();
    let recovery = w.movement_order(blocker).unwrap().destination;
    w.formations.get_mut(&leader).unwrap().members[1].detached = true;
    let from = w.unit(follower).unwrap().position;
    w.install_formation_route(
        index,
        from,
        recovery,
        recovery,
        VecDeque::new(),
        None,
        false,
        true,
    );
    w.tick.0 = (8 - u64::from(follower.0) % 8) % 8;
    assert!(w.destination_point_reserved(recovery, follower));
    let slot = w.formation_destination_slot(follower);
    w.replace_occupied_arrival(index);
    assert_eq!(w.units[index].formation, Some(leader));
    assert_eq!(w.formation_destination_slot(follower), slot);
    assert_eq!(w.units[index].order.unwrap().destination, recovery);
}

impl GameWorld {}

#[test]
fn an_ahead_member_keeps_advancing_on_an_offensive_click() {
    for attack_move in [false, true] {
        let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
        let start = WorldPosition::new(100 * 1024 + 512, 100 * 1024 + 512);
        let id = w.spawn_kind(PlayerId(0), UnitKind::Militia, start).unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &[id],
            Formation::Line,
            WorldPosition::new(150 * 1024 + 512, start.y),
            false,
            attack_move,
        )
        .unwrap();
        // Traffic can leave a body ahead of its group's forming slot. The
        // offensive posture must not make it stand waiting for that slot.
        for _ in 0..10 {
            w.advance();
        }
        let old = w.unit(id).unwrap().position;
        let ahead = WorldPosition::new(old.x + 4 * 1024, old.y);
        let index = w.lookup[&id];
        w.collisions.relocate(id, old.tile_floor(), ahead, false);
        w.units[index].state.position = ahead;
        let group = w.formations.get_mut(&id).unwrap();
        group.direct = false;
        group.form_distance = 0;
        group.members[0].following_corridor = false;
        group.members[0].progress = group.progress + 4 * 1024;
        w.advance_formations(&mut Vec::new(), &mut Default::default());
        let motion = w.formation_motion(index).unwrap();
        assert!(
            motion.target.x > ahead.x,
            "attack_move={attack_move} {motion:?} {}",
            w.group_density_probe(id)
        );
    }
}

mod queued;
mod stopped;
mod waiting;

#[test]
fn a_corridor_follower_waits_for_the_slot_centre_to_clear() {
    use crate::game_world::terrain_fixtures::{build, trees};

    for tree in [Some(104), Some(101), None] {
        let mut f = build("army-woods");
        let w = &mut f.world;
        let start = WorldPosition::from_tile_center(TileCoord::new(30, 100)).unwrap();
        if let Some(y) = tree {
            trees(w, TileRect::from_xywh(30, y, 1, 1));
        }
        let id = w.spawn_kind(PlayerId(0), UnitKind::Militia, start).unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &[id],
            Formation::Line,
            WorldPosition::new(start.x + 40 * 1024, start.y),
            false,
            false,
        )
        .unwrap();
        let mut group = w.formations.remove(&id).unwrap();
        group.form_distance = 0;
        group.members[0].offset = WorldPosition::new(4 * 1024, 0);
        group.members[0].following_corridor = true;
        w.prepare_group_targets(id, &mut group);
        let member = &group.members[0];
        assert_eq!(member.ideal.tile_floor(), TileCoord::new(30, 104));
        assert_eq!(member.following_corridor, tree.is_some());
    }
}

#[test]
fn an_unwatched_column_keeps_up_with_its_anchor_on_a_road() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    for x in 20..200 {
        w.economy.roads.insert(TileCoord::new(x, 100));
    }
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(30))
        .unwrap();
    w.issue_formation_move(PlayerId(0), &[id], Formation::Line, at(190), false, false)
        .unwrap();
    for _ in 0..300 {
        w.advance();
    }
    let group = &w.formations[&id];
    assert!(group.column_since.is_some());
    assert!(group.anchor.x > at(35).x);
    assert!(path::distance(group.anchor, w.unit(id).unwrap().position) < 64);
}

#[test]
fn separate_player_orders_keep_their_own_destinations_out_of_view() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(10)).unwrap()).unwrap();
    let player = PlayerId(0);
    w.set_human_seats(&[player]);
    let at = |x, y| WorldPosition::new(x * 1024, y * 1024);
    // Both origins and both goals fall in the same AI assembly buckets.
    let orders = [62, 65].map(|y| {
        let id = w.spawn_kind(player, UnitKind::Militia, at(62, y)).unwrap();
        let goal = at(144, y);
        w.issue_formation_move(player, &[id], Formation::Line, goal, false, false)
            .unwrap();
        (id, w.formations[&id].destination)
    });
    for _ in 0..80 {
        w.advance();
    }
    assert_eq!(w.formations.len(), 2);
    for (id, goal) in orders {
        assert_eq!(w.formations[&id].destination, goal);
        assert!(w.formations[&id].column_since.is_none());
        assert!(w.unit(id).unwrap().position.x > 62 * 1024);
    }
}

#[test]
fn a_rider_at_his_column_slot_has_no_catch_up_credit() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x| WorldPosition::new(x * 1024 + 512, 100 * 1024 + 512);
    let player = PlayerId(0);
    let rider = w.spawn_kind(player, UnitKind::Knight, at(100)).unwrap();
    let foot = w.spawn_kind(player, UnitKind::Militia, at(101)).unwrap();
    let ids = [rider, foot];
    w.issue_formation_move(player, &ids, Formation::Line, at(150), false, false)
        .unwrap();
    let index = w.lookup[&rider];
    let group = w.formations.get_mut(&rider).unwrap();
    group.pace = (10, 1);
    group.progress = 8192;
    group.packing_files = 1;
    group.long_files = false;
    group.column_back = 4096;
    let slot = group.slot_offset(&group.members[0]);
    assert!(slot.y < group.members[0].offset.y);
    group.members[0].progress = group.progress + i64::from(slot.y);
    assert_eq!(w.formation_motion(index).unwrap().budget, 10);
    w.formations.get_mut(&rider).unwrap().members[0].progress -= 1;
    assert_eq!(w.formation_motion(index).unwrap().budget, 15);
}

#[test]
fn a_nearby_archers_distant_order_does_not_redirect_a_march() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::new(x * 1024 + 512, 100 * 1024 + 512);
    let player = PlayerId(0);
    let archer = w.spawn_kind(player, UnitKind::Archer, at(99)).unwrap();
    let soldier = w.spawn_kind(player, UnitKind::Militia, at(100)).unwrap();
    let mut house = |x| {
        let rect = aoe_core::TileRect::from_xywh(x, 101, 2, 2);
        w.insert_building(PlayerId(1), BuildingKind::House, rect, true)
            .unwrap()
    };
    let distant = house(40);
    let local = house(103);
    w.issue_attack(player, archer, distant).unwrap();
    w.issue_formation_move(player, &[soldier], Formation::Line, at(150), false, true)
        .unwrap();
    w.tick.0 = (4 - u64::from(soldier.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(archer).unwrap().attack_target, Some(distant));
    assert_eq!(w.unit(soldier).unwrap().attack_target, Some(local));
}
