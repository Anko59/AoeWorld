//! A player's order on a Ranger's scout takes it from the crew.
use super::*;
use aoe_core::{PlayerId, TileCoord, WorldConfig};
use aoe_simulation::{GameWorld, UnitKind};

#[test]
fn an_attack_order_or_auto_scout_off_releases_the_scout() {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(58)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let me = PlayerId(0);
    let ranger = w.spawn_kind(me, UnitKind::Ranger, at(40, 40)).unwrap();
    let scouts: Vec<_> = (0..4)
        .map(|n| {
            w.spawn_kind(me, UnitKind::Scout, at(41 + 2 * n, 42))
                .unwrap()
        })
        .collect();
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(100, 100))
        .unwrap();
    for _ in 0..5 * u64::from(w.config().tick_hz) {
        w.advance();
    }
    assert!(scouts.iter().all(|&id| w.ranger_of(id) == Some(ranger)));
    for action in [
        PendingAction::Attack {
            entity_id: scouts[0],
            target_id: enemy,
        },
        PendingAction::AttackSelection {
            entity_ids: vec![scouts[1]],
            target_id: enemy,
        },
        PendingAction::AutoScout {
            entity_id: scouts[2],
            enabled: false,
        },
    ] {
        assert_eq!(apply(&mut w, me, action), CommandResult::Accepted);
    }
    let kept: Vec<_> = scouts.iter().map(|&id| w.ranger_of(id)).collect();
    assert_eq!(kept, [None, None, None, Some(ranger)]);
}

/// Play three standard village starts through the actual Stable queue, with
/// the relevant upgrades already paid for when the Ranger comes out.
#[tokio::test]
async fn ranger_trains_a_new_explorer_in_every_playable_age() {
    use aoe_simulation::{Age, BuildingKind as B, LateGameSeat, Tech};
    let me = PlayerId(0);
    for (age, kind) in [
        (Age::Feudal, UnitKind::Scout),
        (Age::Castle, UnitKind::LightCavalry),
        (Age::Imperial, UnitKind::Hussar),
    ] {
        let game = GameplayService::new(Seed(3085));
        let mut world = game.world.write().await;
        let config = world.config();
        let center = TileCoord::new(config.width_tiles / 2, config.height_tiles / 2);
        let start = world.units().map(|u| u.id).collect::<Vec<_>>();
        let seat = LateGameSeat {
            age,
            buildings: if age >= Age::Castle {
                vec![(B::Stable, 1), (B::House, 3), (B::Castle, 1)]
            } else {
                vec![(B::Stable, 1), (B::House, 3)]
            },
            stockpile: 5000,
            radius: 16,
            ..Default::default()
        };
        world.seed_late_game(me, center, &seat).unwrap();
        let stable = world.player_buildings_of(me, B::Stable).next().unwrap().id;
        let hz = world.config().tick_hz;
        for (required, tech) in [
            (Age::Castle, Tech::LightCavalry),
            (Age::Imperial, Tech::Hussar),
        ] {
            if age >= required {
                world.issue_research(me, stable, tech).unwrap();
                for _ in 0..60 * hz {
                    world.advance();
                }
                assert!(world.has_researched(me, tech));
            }
        }
        world.issue_train(me, stable, UnitKind::Ranger).unwrap();
        drop(world);
        for _ in 0..105 * hz {
            game.tick().await;
        }
        let mut world = game.world.write().await;
        let ranger = world.ranger_cards(me)[0].0;
        assert!(
            world.units().any(|u| {
                u.kind == kind
                    && !start.contains(&u.id)
                    && u.auto_scout
                    && world.ranger_of(u.id) == Some(ranger)
            }),
            "no new {kind:?} exploring for the {age:?} Ranger"
        );
        if age >= Age::Castle {
            let spy = world.units().find(|u| u.kind == UnitKind::Spy).unwrap().id;
            assert_eq!(world.ranger_of(spy), Some(ranger));
            let stop = PendingAction::Stop { entity_id: spy };
            assert_eq!(apply(&mut world, me, stop), CommandResult::Accepted);
            assert_eq!(world.ranger_of(spy), None);
        }
    }
}

#[tokio::test]
async fn spies_demo_streams_the_owners_offer_and_reports_on_a_moving_king() {
    use aoe_simulation::{BuildingKind as B, Tech};
    let game = GameplayService::spies_demo(Seed(7)).unwrap();
    let (us, them) = (PlayerId(0), PlayerId(1));
    let (sender, mut receiver) = mpsc::channel(256);
    let (session, _) = game.register(None, sender).await;
    game.subscribe(
        session,
        1,
        aoe_core::TileRect::from_xywh(80, 110, 38, 38),
        true,
    )
    .await;
    let mut offer = None;
    while let Ok(message) = receiver.try_recv() {
        let bytes = aoe_protocol::encode_gameplay_server(&message).unwrap();
        if let GameplayServerMessage::Snapshot { players, .. } =
            aoe_protocol::decode_gameplay_server(&bytes).unwrap()
        {
            offer = Some(players.into_iter().find(|p| p.player == us).unwrap().spies);
        }
    }
    let quote = offer.unwrap();
    assert_eq!((quote.gold, quote.targets), (346, vec![them]));
    assert!(quote.kings.is_empty());
    let mut w = game.world.write().await;
    let town = w
        .player_buildings_of(them, B::TownCenter)
        .next()
        .unwrap()
        .id;
    assert!(w.remembered_building(us, town).is_some());
    let card = w.ranger_cards(us)[0].1;
    assert_eq!(card.spies, 2);
    assert!(card.watches.iter().flatten().any(|w| w.0 == them));
    let castle = w.player_buildings_of(us, B::Castle).next().unwrap().id;
    let gold = w.player_economy(us).unwrap().stockpile.gold;
    w.issue_research(us, castle, Tech::Spies).unwrap();
    assert_eq!(w.player_economy(us).unwrap().stockpile.gold, gold - 346);
    let before = w.unit(w.king(them).unwrap().0).unwrap().position;
    for _ in 0..10 * w.config().tick_hz {
        w.advance();
    }
    let after = w.unit(w.king(them).unwrap().0).unwrap().position;
    assert_ne!(before.tile_floor(), after.tile_floor());
    assert_eq!(w.spies_marks(us), vec![(them, after.tile_floor(), 100)]);
    assert!(w.spies_marks(them).is_empty());
}
