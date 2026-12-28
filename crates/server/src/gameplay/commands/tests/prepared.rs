//! Group moves decided ahead on the workers end as if decided in order.
use super::*;
use aoe_core::{DiplomacyMessage, Formation, PlayerId, TileCoord};
use aoe_protocol::DiplomaticStance;
use aoe_simulation::{GameWorld, UnitKind};

const OWNER: PlayerId = PlayerId(0);
const RIVAL: PlayerId = PlayerId(1);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A village, the rival's town centre, and a band of the rival a few tiles
/// beside the village's.
fn world() -> (GameWorld, Vec<EntityId>, TileCoord) {
    let (mut world, _) = GameWorld::default_with_village(Seed(7));
    let centre = world.buildings().next().unwrap().footprint.min;
    let seat = TileCoord::new(centre.x + 24, centre.y + 24);
    world.place_town_center(RIVAL, seat).unwrap();
    let ids = (0..12)
        .map(|n| {
            let place = at(centre.x + 12 + n % 4, centre.y + n / 4);
            world.spawn_kind(RIVAL, UnitKind::Militia, place).unwrap()
        })
        .collect();
    (world, ids, centre)
}

fn march(unit_ids: &[EntityId], destination: WorldPosition, attack_move: bool) -> PendingAction {
    PendingAction::Formation {
        unit_ids: unit_ids.to_vec(),
        formation: Formation::Line,
        destination: Some(destination),
        queued: false,
        attack_move,
    }
}

/// The answers of one tick's orders and the world some ticks later. Without
/// `workers` every order is decided where it is applied.
fn play(
    mut world: GameWorld,
    orders: &[(PlayerId, PendingAction)],
    workers: Option<usize>,
) -> (Vec<CommandResult>, [u8; 32]) {
    let mut prepared = match workers {
        Some(count) => rayon::ThreadPoolBuilder::new()
            .num_threads(count)
            .build()
            .unwrap()
            .install(|| prepare_batch(&world, orders.iter().map(|(p, action)| (*p, action)))),
        None => Vec::new().into_iter(),
    };
    let results = orders
        .iter()
        .map(|(player, action)| {
            let prepared = prepared.next().flatten();
            apply_prepared(&mut world, *player, action.clone(), prepared)
        })
        .collect();
    for _ in 0..40 {
        world.advance();
    }
    (results, world.canonical_hash())
}

#[test]
fn an_accepted_stance_reply_is_seen_by_the_moves_after_it() {
    let build = || {
        let (mut world, ids, centre) = world();
        world.introduce(OWNER, RIVAL);
        let ask = DiplomacyMessage::RequestStance(DiplomaticStance::Neutral);
        world.send_diplomacy(OWNER, RIVAL, ask).unwrap();
        let request = world.diplomacy_log(RIVAL).last().unwrap().id;
        (world, ids, centre, request)
    };
    let answer = |accepted| {
        let (_, ids, centre, request) = build();
        let reply = PendingAction::DiplomacyMessage {
            player: OWNER,
            message: DiplomacyMessage::Reply { request, accepted },
        };
        let storm = march(&ids, at(centre.x + 1, centre.y + 1), true);
        [(RIVAL, reply), (RIVAL, storm)]
    };
    // An enemy's town centre is a target; a neutral's is only in the way.
    let in_order = play(build().0, &answer(true), None);
    assert_eq!(in_order.0[0], CommandResult::Accepted);
    assert_ne!(in_order.0[1], CommandResult::Accepted);
    assert_eq!(play(build().0, &answer(true), Some(1)), in_order);
    let refused = play(build().0, &answer(false), None);
    assert_eq!(refused.0, [CommandResult::Accepted; 2]);
    assert_eq!(play(build().0, &answer(false), Some(1)), refused);
}

#[test]
fn prepared_moves_play_as_moves_decided_in_order_at_any_worker_count() {
    let build = || {
        let (mut world, mut ids, centre) = world();
        ids.extend((0..12).map(|n| {
            let place = at(centre.x + 12 + n % 4, centre.y + 8 + n / 4);
            world.spawn_kind(OWNER, UnitKind::Militia, place).unwrap()
        }));
        (world, ids, centre)
    };
    let (_, ids, centre) = build();
    let (rivals, own) = ids.split_at(12);
    let far = at(centre.x + 30, centre.y + 4);
    let orders = [
        (RIVAL, march(rivals, far, false)),
        // The same order again, a part of the band, and somebody else's men.
        (RIVAL, march(rivals, far, false)),
        (
            RIVAL,
            march(&rivals[..5], at(centre.x + 20, centre.y), true),
        ),
        (RIVAL, march(own, far, false)),
        (OWNER, march(own, at(centre.x + 25, centre.y + 9), true)),
        (
            RIVAL,
            PendingAction::Delete {
                entity_ids: rivals[5..7].to_vec(),
            },
        ),
        (RIVAL, march(rivals, at(centre.x + 24, centre.y), false)),
    ];
    let in_order = play(build().0, &orders, None);
    assert_eq!(in_order.0[0], CommandResult::Accepted);
    assert_ne!(in_order.0[3], CommandResult::Accepted);
    for workers in [1, 6] {
        assert_eq!(
            play(build().0, &orders, Some(workers)),
            in_order,
            "{workers} workers"
        );
    }
}
