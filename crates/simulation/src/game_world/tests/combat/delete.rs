//! Owner delete: units die and buildings fall through the normal death and
//! destruction paths; foundations refund; other players' entities are refused.
use super::*;

/// The rest of a marching group goes on as if the deleted soldiers had left it
/// one at a time, though it is rewritten once.
#[test]
fn deleting_part_of_a_marching_group_rewrites_the_rest_once() {
    let march = || {
        let mut world = world();
        let mut armies = Vec::new();
        for (owner, y) in [(PlayerId(0), 100), (PlayerId(1), 150)] {
            let ids: Vec<_> = (0..12)
                .map(|n| {
                    world
                        .spawn_militia(owner, at(100 + n % 4, y + n / 4))
                        .unwrap()
                })
                .collect();
            let form = aoe_core::Formation::Line;
            world
                .issue_formation_move(owner, &ids, form, at(160, y), false, false)
                .unwrap();
            armies.push(ids);
        }
        advance(&mut world, 40);
        assert!(
            armies
                .iter()
                .flatten()
                .all(|&id| world.formation(id).is_some())
        );
        world.economy.tick_work.group_members_rewritten = 0;
        (world, armies)
    };
    let (mut fast, armies) = march();
    let (mut slow, _) = march();
    // The carrier of the group's route goes, and so does the next in line.
    let ids = &armies[0];
    let dead = [ids[0], ids[1], ids[4], ids[9]];
    fast.issue_delete(PlayerId(0), &dead).unwrap();
    for id in dead {
        slow.leave_group(id);
    }
    slow.issue_delete(PlayerId(0), &dead).unwrap();
    assert_eq!(fast.economy.tick_work.group_members_rewritten, 8);
    assert_eq!(
        slow.economy.tick_work.group_members_rewritten,
        11 + 10 + 9 + 8
    );
    for &id in armies.iter().flatten() {
        assert_eq!(fast.unit(id), slow.unit(id));
        assert_eq!(fast.formation(id), slow.formation(id));
    }
    // A body keeps the route flag it died with, which nothing reads: compare
    // the whole worlds once the bodies are gone.
    let decay = ticks_until(&mut fast, 2_000, |world| {
        dead.iter().all(|&id| world.unit(id).is_none())
    });
    advance(&mut slow, decay);
    assert_eq!(fast.canonical_hash_hex(), slow.canonical_hash_hex());
}
