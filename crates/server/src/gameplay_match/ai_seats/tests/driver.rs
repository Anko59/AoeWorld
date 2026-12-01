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
    rules.civilisations = (1..=3).map(CivilisationRules::new).collect();
    rules.civilisations[1].set_tech_available(aoe_simulation::Tech::Loom, false);
    let state = match_state_with_rules(rules).await;
    let game = state.gameplay.read().await.clone();
    for slot in game
        .slot_infos()
        .await
        .into_iter()
        .filter(|slot| !slot.human)
    {
        let seat = Seat::connect(&game, slot, true).await.unwrap();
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
    let view_tick = tokio::time::timeout(Duration::from_secs(10), ready)
        .await
        .expect("the brain starts")
        .unwrap();

    tokio::time::timeout(Duration::from_secs(10), async {
        // Even a seat with an unchanged view gets a heartbeat by tick 10.
        for index in 0..10 {
            game.tick_overlapped((2..9).contains(&index)).await;
        }
    })
    .await
    .expect("the ticks finish while the brain is blocked");
    let later_tick = game.inspect_scale_world(|world| world.tick().0).await;
    assert_eq!(later_tick, view_tick + 10);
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
        next_view >= later_tick,
        "the next job reads the latest view"
    );
}
