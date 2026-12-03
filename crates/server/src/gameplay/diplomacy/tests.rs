use super::*;
use aoe_core::{Seed, TileCoord};
use aoe_simulation::TileVisibility;

#[tokio::test]
async fn human_flare_view_is_allied_without_revealing_the_signalled_tile() {
    let player = PlayerId(0);
    let ally = PlayerId(1);
    let tile = TileCoord::new(192, 192);
    let service = super::super::GameplayService::diplomacy_demo(Seed(7), true).unwrap();
    let mut world = service.world.write().await;
    world
        .set_diplomatic_stance(ally, player, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(
        super::super::commands::apply(
            &mut world,
            ally,
            super::super::PendingAction::AlliedFlare(tile),
        ),
        aoe_protocol::CommandResult::Accepted
    );
    let frame = view(&world, &service.slots, player, 4, false, None).unwrap();
    assert_eq!(frame.flares.len(), 1);
    assert_eq!((frame.flares[0].player, frame.flares[0].tile), (ally, tile));
    let ai_frame = view(&world, &service.slots, player, 4, true, None).unwrap();
    assert_eq!(ai_frame.flares, frame.flares);
    assert_eq!(world.visibility(player, tile), TileVisibility::Unexplored);

    world
        .set_diplomatic_stance(ally, player, DiplomaticStance::Enemy)
        .unwrap();
    let frame = view(&world, &service.slots, player, 4, false, None).unwrap();
    assert!(frame.flares.is_empty());
    assert!(
        view(&world, &service.slots, player, 4, true, None)
            .unwrap()
            .flares
            .is_empty()
    );
    let sender = view(&world, &service.slots, ally, 4, true, None).unwrap();
    assert_eq!(sender.flares, ai_frame.flares);
    aoe_protocol::encode_gameplay_server(&GameplayServerMessage::Diplomacy(sender)).unwrap();
}

#[tokio::test]
async fn viewer_receives_a_name_and_only_their_own_allies_market_positions() {
    let player = PlayerId(0);
    let ally = PlayerId(1);
    let service = super::super::GameplayService::diplomacy_demo(Seed(7), true).unwrap();
    let mut world = service.world.write().await;
    world
        .set_diplomatic_stance(player, ally, DiplomaticStance::Ally)
        .unwrap();
    let view = view(&world, &service.slots, player, 4, false, None).unwrap();
    assert_eq!(view.seats[1].name.as_deref(), Some("Lyon"));
    assert_eq!(view.stance(ally), DiplomaticStance::Ally);
    let tile = TileCoord::new(192, 192);
    assert_eq!(view.markets, [AlliedMarket { player: ally, tile }]);
    assert!(view.tribute_market.is_some());
    assert_eq!(world.visibility(player, tile), TileVisibility::Unexplored);
    world
        .set_diplomatic_stance(player, ally, DiplomaticStance::Neutral)
        .unwrap();
    assert!(
        super::view(&world, &service.slots, player, 4, false, None)
            .unwrap()
            .markets
            .is_empty()
    );
}
