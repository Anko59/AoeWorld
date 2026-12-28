use super::*;
use crate::gameplay_match::ai_test_state;
use aoe_protocol::CommandResult;
use std::time::Duration;

#[tokio::test]
async fn each_joined_ai_mirror_receives_its_own_civilisation_rules() {
    use crate::gameplay_match::{MatchRules, tests::ai_seats::match_state_with_rules};
    use aoe_sdk::Tech;
    use aoe_simulation::civilisation::CivilisationRules;

    let mut rules = MatchRules::default().with_seed(7);
    rules.civilisations.chosen = (1..=3).map(CivilisationRules::new).map(Some).collect();
    rules.civilisations.chosen[1]
        .as_mut()
        .unwrap()
        .set_tech_available(aoe_simulation::Tech::Loom, false);
    let state = match_state_with_rules(rules).await;
    let game = state.gameplay.read().await.clone();
    for slot in game
        .slot_infos()
        .await
        .into_iter()
        .filter(|slot| !slot.human)
    {
        let seat = Seat::connect(&game, slot, true, AiConfig::default(), false)
            .await
            .unwrap();
        let mirror = seat.mirror.world();
        assert_eq!(mirror.primary_unit_id(), slot.primary_unit_id);
        let civ = mirror.civilisation().unwrap();
        assert_eq!(civ.id(), slot.player.0 + 1);
        assert_eq!(
            civ.technologies().iter().any(|row| row.tech == Tech::Loom),
            slot.player == PlayerId(2)
        );
        game.disconnect(seat.session).await;
    }
}

#[tokio::test]
async fn a_blocked_brain_does_not_hold_the_tick_and_its_late_order_is_applied() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let ai = PlayerId(1);
    let town_center = game
        .inspect_scale_world(|world| world.buildings().find(|b| b.player == ai).unwrap().id)
        .await;
    let (started, ready) = tokio::sync::oneshot::channel();
    let (observed, next_view) = tokio::sync::oneshot::channel();
    let (resume, blocked) = std::sync::mpsc::channel();
    let mut channels = Some((Some(started), Some(observed), blocked));
    let seated = game
        .seat_ai_with(&state, |player| {
            let mut channels = (player == ai).then(|| channels.take().unwrap());
            move |seat: &mut Seat, _stats: &Stats| {
                let Some((started, observed, blocked)) = &mut channels else {
                    return Vec::new();
                };
                let Some(started) = started.take() else {
                    if let Some(observed) = observed.take() {
                        let _ = observed.send(seat.mirror.world().tick());
                    }
                    return Vec::new();
                };
                let _ = started.send(seat.mirror.world().tick());
                if blocked.recv_timeout(Duration::from_secs(30)).is_err() {
                    return Vec::new();
                }
                vec![GameplayClientMessage::TrainOrder {
                    sequence: 1,
                    building_id: town_center,
                    kind: aoe_protocol::UnitKind::Villager,
                }]
            }
        })
        .await;
    assert_eq!(seated, 2);
    // The seat's first observation is built at its first decision tick.
    let mut ready = ready;
    let view_tick = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            game.tick().await;
            if let Ok(tick) = ready.try_recv() {
                break tick;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the brain starts");
    let started_at = game.inspect_scale_world(|world| world.tick().0).await;

    tokio::time::timeout(Duration::from_secs(10), async {
        // Even a seat with an unchanged view gets a heartbeat by tick 10.
        for index in 0..10 {
            game.tick_overlapped((2..9).contains(&index), None).await;
        }
    })
    .await
    .expect("the ticks finish while the brain is blocked");
    let later_tick = game.inspect_scale_world(|world| world.tick().0).await;
    assert_eq!(later_tick, started_at + 10);
    assert!(started_at >= view_tick);
    assert!(game.ai_order_log().is_empty());
    resume.send(()).unwrap();

    let applied = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            game.tick().await;
            if let Some(first) = game.ai_order_log().first() {
                break first.clone();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the delayed order reaches ordinary tick intake");
    assert_eq!(applied.player, ai);
    assert_eq!(applied.sequence, 1);
    assert_eq!(applied.result, CommandResult::Accepted);
    assert!(applied.tick >= later_tick);
    let next_view = tokio::time::timeout(Duration::from_secs(10), next_view)
        .await
        .expect("the brain can decide again")
        .unwrap();
    assert!(
        next_view > view_tick,
        "the next job reads a newer view than the blocked one"
    );
}

#[tokio::test]
async fn a_live_realm_goes_on_after_a_decision_over_the_query_limit() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let ai = PlayerId(1);
    let (decided, next_decision) = tokio::sync::oneshot::channel();
    let mut decided = Some(decided);
    game.seat_ai_with(&state, |player| {
        let mut decided = (player == ai).then(|| decided.take()).flatten();
        let mut first = true;
        move |_: &mut Seat, _: &Stats| {
            if decided.is_some() && std::mem::take(&mut first) {
                std::panic::resume_unwind(Box::new(aoe_ai::sdk_view::QueryLimitExceeded));
            }
            if let Some(decided) = decided.take() {
                let _ = decided.send(());
            }
            Vec::new()
        }
    })
    .await;

    let mut next_decision = next_decision;
    tokio::time::timeout(Duration::from_secs(20), async {
        while next_decision.try_recv().is_err() {
            game.tick().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the realm decides again after the dropped decision");
}

/// Every answer the AI can ask of the world, as text, so two models compare.
fn answers(world: &aoe_sdk::World) -> Vec<String> {
    use aoe_ai::View;
    use aoe_sdk::{ResourceKind, Visibility};
    let mut out = vec![
        format!("{:?}", View::tick(world)),
        format!("{:?}", View::me(world)),
        format!("{:?}", View::economy(world)),
        format!("{:?}", View::my_units(world)),
        format!("{:?}", View::my_buildings(world)),
        format!("{:?}", View::visible_enemies(world)),
        format!("{:?}", View::visible_neutrals(world)),
        format!("{:?}", View::known_enemy_buildings(world)),
        format!("{:?}", View::town_center(world)),
        format!("{:?}", View::animals(world)),
        format!("{:?}", View::relics(world)),
        format!("{:?}", View::diplomacy(world)),
        format!("{:?}", aoe_sdk::World::projectiles(world)),
    ];
    for kind in [
        ResourceKind::Food,
        ResourceKind::Wood,
        ResourceKind::Gold,
        ResourceKind::Stone,
    ] {
        out.push(format!("{:?}", View::resources(world, kind)));
    }
    let (width, height) = View::map_size(world);
    let mut seen = [0_usize; 3];
    for y in (0..height).step_by(3) {
        for x in (0..width).step_by(3) {
            let at = View::visibility(world, (x, y));
            seen[match at {
                Visibility::Visible => 0,
                Visibility::Explored => 1,
                _ => 2,
            }] += 1;
            out.push(format!("{at:?}"));
        }
    }
    assert!(seen[0] > 0, "the scene shows the seat something");
    out
}

#[tokio::test]
async fn an_observation_answers_every_query_as_the_frames_do() {
    let state = ai_test_state(12).await;
    let game = state.gameplay.read().await.clone();
    let slot = game
        .slot_infos()
        .await
        .into_iter()
        .find(|slot| !slot.human)
        .unwrap();
    // The frames side: an ordinary AI session, which still gets frames.
    let (sender, mut frames) = mpsc::channel(SEAT_QUEUE);
    let (session, welcome) = game.join_slot(slot.token, sender).await.unwrap();
    let mut mirror = Mirror::new(&welcome).unwrap();
    game.dispatch_client_message(session, mirror.first_subscribe())
        .await;
    let mut observer = Mirror::new(&welcome).unwrap();
    if let Some(rules) = game
        .world
        .read()
        .await
        .civilisation_rules(slot.player)
        .cloned()
    {
        observer.set_civilisation(Civilisation::from_rules(rules));
    }
    // A foreign unit beside the seat's first building, to be seen. It is
    // placed just before a compared tick, the town's arrows being quick.
    let foe = PlayerId(slot.player.0 % 2 + 1);
    let mut seen = 0;
    let mut compared = 0;
    for step in 0..120_u64 {
        game.tick().await;
        while let Ok(message) = frames.try_recv() {
            mirror.apply(message);
        }
        // Follow the view as the brain would, so regions are not the start's.
        if let Some(subscribe) = mirror.take_subscribe() {
            game.dispatch_client_message(session, subscribe).await;
        }
        let tick = game.inspect_scale_world(|world| world.tick().0).await;
        if tick % 20 == 18 {
            let mut world = game.world.write().await;
            let footprint = world
                .buildings()
                .find(|b| b.player == slot.player)
                .unwrap()
                .footprint;
            let placed = (2..12).find_map(|gap| {
                let at = TileCoord::new(footprint.max.x + 1, footprint.max.y + gap);
                let at = aoe_core::WorldPosition::from_tile_center(at).unwrap();
                world.spawn_unit(foe, at).ok()
            });
            assert!(placed.is_some(), "room for a foreign unit");
        }
        // The frames' fog is rebuilt every 20 ticks: compare right after it.
        if step < 40 || !tick.is_multiple_of(20) {
            continue;
        }
        let Some(observation) = game.observe_seat(session).await else {
            continue;
        };
        observer.observe(observation);
        let (frames, observed) = (answers(mirror.world()), answers(observer.world()));
        assert_eq!(frames.len(), observed.len());
        for (index, (frame, seen)) in frames.iter().zip(&observed).enumerate() {
            assert_eq!(frame, seen, "answer {index} at tick {tick}");
        }
        compared += 1;
        // Answers that are empty on both sides prove nothing: the scene must
        // give the seat resources, animals and a visible foe to compare.
        assert!(!aoe_ai::View::resources(observer.world(), aoe_sdk::ResourceKind::Wood).is_empty());
        assert!(
            aoe_ai::View::visible_enemies(observer.world())
                .iter()
                .all(|unit| unit.managed_by.is_none() && unit.home_castle.is_none()),
            "a foreign unit's hierarchy is not shown"
        );
        seen += aoe_ai::View::visible_enemies(observer.world()).len();
    }
    assert!(compared >= 2, "compared {compared} times");
    assert!(seen > 0, "a foreign unit is seen in {compared} comparisons");
    game.disconnect(session).await;
}

#[tokio::test]
async fn a_rust_seat_gets_an_observation_each_period_and_no_frames() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let slot = game
        .slot_infos()
        .await
        .into_iter()
        .find(|slot| !slot.human)
        .unwrap();
    let mut seat = Seat::connect(&game, slot, true, AiConfig::default(), false)
        .await
        .unwrap();
    let (sender, _held) = mpsc::channel(8);
    let (other, welcome) = game.join_slot(slot.token, sender).await.unwrap();
    game.disconnect(other).await;
    let period =
        crate::gameplay::observation_period(game.tick_hz().await, AiConfig::default().decision_hz);
    let mut seen = Vec::new();
    let mut built = false;
    for step in 0..90_u64 {
        game.tick().await;
        if !built && step == 25 {
            // A new building the seat has to hear of through the changes
            // kept for it, though it reads only every third observation.
            let mut world = game.world.write().await;
            let footprint = world
                .buildings()
                .find(|b| b.player == slot.player)
                .unwrap()
                .footprint;
            built = (-60..60).step_by(4).any(|dy| {
                (-60..60).step_by(4).any(|dx| {
                    let at = TileCoord::new(footprint.min.x + dx, footprint.min.y + dy);
                    at.x > 0 && at.y > 0 && world.place_town_center(slot.player, at).is_ok()
                })
            });
            assert!(built, "room for a building");
        }
        // The seat reads every few observations: the ones between are held
        // and absorbed into the next.
        if step % 25 == 24
            && let Some(observation) = game.ai_seats.take(seat.session)
        {
            seen.push(observation.tick.0);
            seat.feed(Vec::new(), Some(observation));
        }
    }
    // Hear of the building through changes alone, as a whole look would say.
    let mut whole = Mirror::new(&welcome).unwrap();
    let last = loop {
        game.tick().await;
        if let Some(observation) = game.ai_seats.take(seat.session) {
            seat.feed(Vec::new(), Some(observation));
            break game.inspect_scale_world(|world| world.tick().0).await;
        }
    };
    whole.observe(game.observe_seat(seat.session).await.unwrap());
    // The start-kit Steward staffs the new foundation, whose progress then moves every tick: the
    // mirror and the whole look agree on every other field, so compare a foundation without its
    // progress and hit points (#1976).
    let settled = |world: &aoe_sdk::World| {
        let mut buildings = aoe_ai::View::my_buildings(world);
        for b in buildings.iter_mut().filter(|b| !b.complete) {
            (b.progress, b.hp) = (0, 0);
        }
        format!("{buildings:?}")
    };
    assert_eq!(
        settled(seat.mirror.world()),
        settled(whole.world()),
        "at tick {last}"
    );
    assert!(aoe_ai::View::my_buildings(seat.mirror.world()).len() >= 2);
    assert!(seen.len() >= 3, "observations at {seen:?}");
    for tick in &seen {
        assert!((tick + seat.session).is_multiple_of(period), "{tick}");
    }
    assert!(seat.mirror.world().ready());
    assert!(
        seat.receiver.try_recv().is_err(),
        "no snapshot or tick frame is queued for a Rust seat"
    );
    game.disconnect(seat.session).await;
}

#[tokio::test]
async fn candidate_controls_the_brain_and_observation_schedule() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let slot = game
        .slot_infos()
        .await
        .into_iter()
        .find(|slot| !slot.human)
        .unwrap();
    let config = AiConfig {
        decision_hz: 1.0,
        base_villagers: 59,
        ..AiConfig::default()
    };
    let seat = Seat::connect(&game, slot, true, config, false)
        .await
        .unwrap();
    assert_eq!(seat.brain.config.base_villagers, 59);
    let ticks = u64::from(game.tick_hz().await);
    assert_eq!(seat.period, ticks);
    for _ in 0..2 * ticks {
        game.tick().await;
        let tick = game.tick_and_units().await.0;
        assert_eq!(
            game.ai_seats.take(seat.session).is_some(),
            (tick + seat.session).is_multiple_of(ticks)
        );
    }
}

#[tokio::test]
async fn stepped_seats_keep_distinct_cadences_after_reordering() {
    use crate::gameplay_match::ai_seats::SteppedSeats;
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let configs = [
        AiConfig::default(),
        AiConfig {
            decision_hz: 1.0,
            ..AiConfig::default()
        },
    ];
    let mut seats = SteppedSeats::with_candidates(&state, &game, Some(&configs), false).await;
    let ticks = game.tick_hz().await;
    // Allow time for both mirrors to load their terrain.
    for _ in 0..5 * ticks {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
    }
    let decisions = || game.rust_ai_perf()["decisions"].as_u64().unwrap();
    let before = decisions();
    for _ in 0..2 * ticks {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
    }
    assert_eq!(decisions() - before, 6);
}

mod fog;
mod pacts;

#[tokio::test]
async fn the_merged_winner_plays_its_seat_and_todays_ai_the_other() {
    use aoe_ai::levels::{LEVELS, Level};

    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let winner = LEVELS.iter().find(|entry| entry.level == Level::Middle);
    assert!(winner.is_some());
    game.choose_ai(&[winner, None]).await;
    assert_eq!(game.seat_ai(&state).await, 2);
    let played = |player| {
        let log = game.ai_order_log();
        log.iter()
            .any(|order| order.player == player && order.result == CommandResult::Accepted)
    };
    tokio::time::timeout(Duration::from_secs(60), async {
        while !played(PlayerId(1)) || !played(PlayerId(2)) {
            game.tick().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("both realms give orders the game accepts");
}

mod optional;
