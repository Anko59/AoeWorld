use super::*;

const COUNT: usize = 400;

fn army() -> (GameWorld, Vec<EntityId>) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let ids = (0..COUNT as i32)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(40 + n % 20, 100 + n / 20))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let goal = at(200, 110);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
        .unwrap();
    (w, ids)
}

/// A whole front stuck at once hands the group on from one blocked soldier to
/// the next. Sent off one by one, each hand-over tells every member.
#[test]
fn a_blocked_front_of_a_big_group_tells_its_members_of_the_new_carrier_once() {
    for (blocked, carrier) in [(300, 300), (COUNT, COUNT - 1)] {
        let (mut together, ids) = army();
        let (mut one_by_one, _) = army();
        WORK.set(0);
        together.detach_members(&ids[..blocked]);
        let work = WORK.replace(0);
        for id in &ids[..blocked] {
            one_by_one.detach_members(&[*id]);
        }
        let simple = WORK.get();
        assert!(work <= 5 * COUNT as u64, "{work} for {blocked} of {COUNT}");
        assert!(simple > 100 * COUNT as u64, "fixture: {simple}");
        for id in &ids {
            let unit = &together.units[together.lookup[id]];
            assert_eq!(unit.formation, Some(ids[carrier]));
        }
        let group = &together.formations[&ids[carrier]];
        assert!(group.members[..carrier].iter().all(|m| m.detached));
        assert!(!group.members[carrier].detached);
        assert_eq!(together.canonical_hash(), one_by_one.canonical_hash());
    }
}

/// The carrier need not be the first member, and some may be away already.
#[test]
fn the_group_goes_to_the_first_member_still_with_it() {
    let (mut together, ids) = army();
    let (mut one_by_one, _) = army();
    for w in [&mut together, &mut one_by_one] {
        w.detach_members(&ids[..3]);
        let group = w.formations.get_mut(&ids[3]).unwrap();
        group.members[1].detached = false;
        group.members[5].detached = true;
    }
    let blocked = [ids[1], ids[3], ids[4], ids[9]];
    together.detach_members(&blocked);
    for id in blocked {
        one_by_one.detach_members(&[id]);
    }
    let first = &together.units[together.lookup[&ids[0]]];
    assert_eq!(first.formation, Some(ids[6]));
    assert_eq!(together.canonical_hash(), one_by_one.canonical_hash());
}
