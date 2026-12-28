use super::*;
use aoe_core::Seed;

struct Script(Mutex<VecDeque<Value>>);
impl provider::Model for Script {
    fn complete(&self, messages: &[Value]) -> Option<String> {
        assert_eq!(messages[0]["role"], "system");
        self.0
            .lock()
            .unwrap()
            .pop_front()
            .map(|reply| reply.to_string())
    }
}
fn script(replies: Vec<Value>) -> Script {
    Script(Mutex::new(replies.into()))
}

#[test]
fn eight_calls_across_read_rounds_and_a_failed_provider() {
    let model = script(vec![
        json!({"calls":[{"tool":"reports","since":12}]}),
        json!({"calls":vec![json!({"tool":"notes","text":"winter"});10]}),
    ]);
    let calls = provider::wake(&model, "Marshal", json!({"reports":[{"tick":14}]})).unwrap();
    assert_eq!(calls.len(), 8);
    assert_eq!(calls[0].since, 12);
    assert!(provider::wake(&model, "Chancellor", json!({})).is_none());
}

#[test]
fn private_notes_and_messages_are_separate_from_the_shared_board() {
    let mut realm = Realm::default();
    realm.seats.insert("Chancellor".into(), Seat::default());
    let mut seat = Seat::default();
    let mut next = 0;
    let model = script(vec![json!({"calls":[
        {"tool":"notes","text":"inspect army"},
        {"tool":"message_seat","seat":"Chancellor","text":"need wood"},
        {"tool":"council_board","text":"winter"},
        {"tool":"say_to_king","text":"We march."}
    ]})]);
    for call in provider::wake(&model, "Marshal", json!({})).unwrap() {
        seat.apply("Marshal", call, &mut realm, &mut next);
    }
    assert_eq!(seat.notes, "inspect army");
    assert!(realm.seats["Chancellor"].notes.is_empty());
    assert!(realm.seats["Chancellor"].inbox[0].ends_with("need wood"));
    assert!(realm.board[0].ends_with("winter"));
    assert!(seat.history[0].ends_with("We march."));
}

#[test]
fn marshal_requests_gold_then_queues_one_replayable_player_command() {
    let (mut w, primary) = GameWorld::general_demo(Seed(7)).unwrap();
    let p = PlayerId(0);
    let game = GameplayService::new(Seed(2));
    let mut seat = Seat::default();
    let mut realm = Realm::default();
    let context = seat.context(&w, p, "Marshal", &realm);
    let castle = w.player_buildings_of(p, B::Castle).next().unwrap().id;
    let name = format!("Castle {}", castle.0);
    assert!(context.to_string().contains(&name));
    assert!(!context.to_string().contains("TileCoord"));
    let model = script(vec![
        json!({"calls":[{"tool":"raise_general","actor":name},{"tool":"raise_general","actor":name}]}),
    ]);
    let mut next = 0;
    for call in provider::wake(&model, "Marshal", context).unwrap() {
        seat.apply("Marshal", call, &mut realm, &mut next);
    }
    assert_eq!(seat.orders.len(), 1);
    let mut pending = Vec::new();
    seat.dispatch(&game, &w, p, "Marshal", &realm.held, &mut pending);
    assert!(pending.is_empty());
    assert_eq!(
        seat.orders[0].target,
        view::roster(&w, p)
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.at)
    );
    assert!(seat.ledger()[0].get("target").is_none());
    assert_eq!(seat.orders[0].status, "asks");
    seat.orders[0].approved = true;
    seat.orders[0].status = "queued".into();
    seat.dispatch(&game, &w, p, "Marshal", &realm.held, &mut pending);
    let command = pending.pop().unwrap();
    assert_eq!(command.player, p);
    let bytes = postcard::to_allocvec(&command.command.action).unwrap();
    let action = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(
        super::super::commands::apply(&mut w, p, action),
        CommandResult::Accepted
    );
    assert!(w.unit_exists(primary));
}

#[test]
fn no_cross_role_tools_age_ups_or_unnamed_targets() {
    let game = GameplayService::new(Seed(3));
    let w = game.world.try_read().unwrap();
    let mut realm = Realm::default();
    let mut seat = Seat::default();
    let mut next = 0;
    for tool in ["raise_general", "research", "build"] {
        seat.apply(
            "Chancellor",
            Call {
                tool: tool.into(),
                item: "ImperialAge".into(),
                place: "1,2".into(),
                ..Call::default()
            },
            &mut realm,
            &mut next,
        );
    }
    seat.dispatch(
        &game,
        &w,
        PlayerId(0),
        "Chancellor",
        &realm.held,
        &mut Vec::new(),
    );
    assert_eq!(seat.orders.len(), 3);
    assert!(seat.orders.iter().all(|o| o.status.starts_with("refused:")));
}

#[test]
fn the_kings_move_holds_the_general_even_when_a_reply_arrives_in_the_same_tick() {
    let (mut w, _) = GameWorld::general_demo(Seed(13)).unwrap();
    let p = PlayerId(0);
    let at = WorldPosition::from_tile_center(TileCoord::new(120, 120)).unwrap();
    let id = w.spawn_kind(p, U::General, at).unwrap();
    let game = GameplayService::new(Seed(9));
    let mut realm = Realm::default();
    let mut seat = Seat::default();
    let mut next = 0;
    let castle = w.player_buildings_of(p, B::Castle).next().unwrap().id;
    let call = Call {
        tool: "march".into(),
        actor: format!("General {}", id.0),
        place: format!("Castle {}", castle.0),
        ..Call::default()
    };
    seat.apply("Marshal", call, &mut realm, &mut next);
    orders::hold(
        &PendingAction::Move {
            entity_id: id,
            destination: at,
            queued: false,
            attack_move: false,
        },
        &mut realm.held,
    );
    let mut pending = Vec::new();
    seat.dispatch(&game, &w, p, "Marshal", &realm.held, &mut pending);
    assert!(pending.is_empty());
    assert_eq!(seat.orders[0].status, "held by the King");
    // Simulate an out-of-date link from the held attempt.
    seat.orders[0].target = Some(TileCoord::new(1, 1));
    realm.held.retain(|id| orders::still_held(&w, p, *id));
    assert!(realm.held.is_empty());
    seat.dispatch(&game, &w, p, "Marshal", &realm.held, &mut pending);
    assert_eq!(pending.len(), 1);
    assert_eq!(seat.orders[0].target, Some(TileCoord::new(102, 124)));
}

#[test]
fn cancel_drops_an_uncommitted_order_and_expired_orders_are_refused() {
    let game = GameplayService::new(Seed(4));
    let mut w = game.world.try_write().unwrap();
    w.advance();
    let mut realm = Realm::default();
    let mut seat = Seat::default();
    let mut next = 0;
    for tool in ["march", "hold"] {
        seat.apply(
            "Marshal",
            Call {
                tool: tool.into(),
                deadline: Some(0),
                ..Call::default()
            },
            &mut realm,
            &mut next,
        );
    }
    seat.cancel(1);
    seat.dispatch(
        &game,
        &w,
        PlayerId(0),
        "Marshal",
        &realm.held,
        &mut Vec::new(),
    );
    assert_eq!(seat.orders[0].status, "cancelled");
    assert_eq!(seat.orders[1].status, "refused: deadline passed");
}

#[test]
fn distinct_receivers_survive_and_a_second_recruit_is_a_new_order() {
    let mut seat = Seat::default();
    let mut realm = Realm::default();
    let mut next = 0;
    for actor in ["Barracks 1", "Barracks 2", "Barracks 1"] {
        seat.apply(
            "Marshal",
            Call {
                tool: "recruit".into(),
                item: "Militia".into(),
                actor: actor.into(),
                ..Call::default()
            },
            &mut realm,
            &mut next,
        );
    }
    assert_eq!(seat.orders.len(), 2);
    seat.orders[1].status = "accepted".into();
    let again = seat.orders[1].call.clone();
    seat.apply("Marshal", again, &mut realm, &mut next);
    assert_eq!(seat.orders.len(), 3);
    assert_eq!(seat.orders[2].status, "queued");
    assert_ne!(seat.orders[1].id, seat.orders[2].id);
}

#[test]
fn an_unknown_building_suggests_the_castle_in_the_players_roster() {
    let (w, _) = GameWorld::general_demo(Seed(7)).unwrap();
    let mut seat = Seat::default();
    let game = GameplayService::new(Seed(1));
    let mut realm = Realm::default();
    seat.apply(
        "Marshal",
        Call {
            tool: "raise_general".into(),
            actor: "Castel 20".into(),
            ..Call::default()
        },
        &mut realm,
        &mut 0,
    );
    seat.dispatch(
        &game,
        &w,
        PlayerId(0),
        "Marshal",
        &realm.held,
        &mut Vec::new(),
    );
    assert!(seat.orders[0].status.contains("Castle "));
}

#[test]
fn a_cancelled_held_march_never_resumes_and_a_misspelling_suggests_its_destination() {
    let (mut w, _) = GameWorld::general_demo(Seed(13)).unwrap();
    let p = PlayerId(0);
    let at = WorldPosition::from_tile_center(TileCoord::new(120, 120)).unwrap();
    let id = w.spawn_kind(p, U::General, at).unwrap();
    let castle = w.player_buildings_of(p, B::Castle).next().unwrap().id;
    let game = GameplayService::new(Seed(1));
    let mut realm = Realm::default();
    let mut seat = Seat::default();
    seat.context(&w, p, "Marshal", &realm);
    let manager = format!("General {}", id.0);
    assert!(seat.managers.iter().any(|m| m.starts_with(&manager)));
    let mut next = 0;
    for place in [
        format!("Castle {}", castle.0),
        format!("Castel {}", castle.0),
    ] {
        seat.apply(
            "Marshal",
            Call {
                tool: "march".into(),
                actor: format!("General {}", id.0),
                place,
                ..Call::default()
            },
            &mut realm,
            &mut next,
        );
    }
    realm.held.insert(id);
    let mut pending = Vec::new();
    seat.dispatch(&game, &w, p, "Marshal", &realm.held, &mut pending);
    assert_eq!(seat.orders[0].status, "held by the King");
    assert_eq!(seat.orders[0].target, Some(TileCoord::new(102, 124)));
    assert!(
        seat.ledger()[1]["status"]
            .as_str()
            .unwrap()
            .contains(&format!("Castle {}", castle.0))
    );
    seat.apply(
        "Marshal",
        Call {
            tool: "cancel_order".into(),
            id: 1,
            ..Call::default()
        },
        &mut realm,
        &mut next,
    );
    realm.held.clear();
    seat.dispatch(&game, &w, p, "Marshal", &realm.held, &mut pending);
    assert_eq!(seat.orders[0].status, "cancelled");
    assert!(pending.is_empty());
}

#[test]
fn tribute_requires_the_kings_approval_even_with_a_full_share() {
    let (w, _) = GameWorld::trade_demo(Seed(13)).unwrap();
    let p = PlayerId(0);
    let mut realm = Realm::default();
    let mut seat = Seat {
        share: 100,
        ..Seat::default()
    };
    let game = GameplayService::new(Seed(1));
    let market = w.player_buildings_of(p, B::Market).next().unwrap().id;
    let call = Call {
        tool: "tribute".into(),
        actor: format!("Market {}", market.0),
        place: format!(
            "Realm {}",
            w.players().find(|r| r.player != p).unwrap().player.0
        ),
        item: "Gold".into(),
        amount: 100,
        ..Call::default()
    };
    let mut next = 0;
    seat.apply("MasterOfCoin", call, &mut realm, &mut next);
    let mut pending = Vec::new();
    seat.dispatch(&game, &w, p, "MasterOfCoin", &realm.held, &mut pending);
    assert!(pending.is_empty());
    assert_eq!(seat.orders[0].status, "asks");
    assert!(seat.orders[0].cost[2] >= 100);
    seat.cancel(1);
    seat.dispatch(&game, &w, p, "MasterOfCoin", &realm.held, &mut pending);
    assert!(pending.is_empty());
}

#[test]
fn each_specialist_can_read_a_report_and_answer_privately() {
    for role in ["Spymaster", "Admiral", "HighChaplain", "MasterOfCoin"] {
        let model = script(vec![
            json!({"calls":[{"tool":"reports"}]}),
            json!({"calls":[{"tool":"say_to_king","text":"Here."}]}),
        ]);
        let calls = provider::wake(&model, role, json!({"reports":[]})).unwrap();
        assert_eq!(calls.len(), 2);
        let mut seat = Seat::default();
        for call in calls {
            seat.apply(role, call, &mut Realm::default(), &mut 0);
        }
        assert!(seat.history[0].starts_with(role));
    }
}

#[test]
fn the_spymaster_can_watch_with_a_ranger_but_the_admiral_cannot() {
    let (mut w, _) = GameWorld::general_demo(Seed(13)).unwrap();
    let p = PlayerId(0);
    let at = WorldPosition::from_tile_center(TileCoord::new(120, 120)).unwrap();
    let ranger = w.spawn_kind(p, U::Ranger, at).unwrap();
    let places = view::roster(&w, p);
    let castle = w.player_buildings_of(p, B::Castle).next().unwrap().id;
    let call = Call {
        tool: "watch".into(),
        actor: format!("Ranger {}", ranger.0),
        place: format!("Castle {}", castle.0),
        ..Call::default()
    };
    assert!(matches!(
        roles::resolve(&w, p, "Spymaster", &call, &places),
        Ok((
            _,
            PendingAction::Ranger {
                command: aoe_protocol::RangerCommand::Watch { .. },
                ..
            },
            _
        ))
    ));
    assert!(roles::resolve(&w, p, "Admiral", &call, &places).is_err());
}

#[test]
fn the_high_chaplain_may_assign_an_abbot_to_collect_relics() {
    let (mut w, _) = GameWorld::general_demo(Seed(13)).unwrap();
    let p = PlayerId(0);
    let at = WorldPosition::from_tile_center(TileCoord::new(120, 120)).unwrap();
    let abbot = w.spawn_kind(p, U::Abbot, at).unwrap();
    let places = view::roster(&w, p);
    let call = Call {
        tool: "relics".into(),
        actor: format!("Abbot {}", abbot.0),
        ..Call::default()
    };
    assert!(matches!(
        roles::resolve(&w, p, "HighChaplain", &call, &places),
        Ok((
            _,
            PendingAction::Abbot {
                command: aoe_protocol::AbbotCommand::CollectRelics,
                ..
            },
            _
        ))
    ));
}

#[test]
fn a_second_sale_rechecks_stock_after_the_first_market_executes() {
    let (mut w, _) = GameWorld::trade_demo(Seed(13)).unwrap();
    let p = PlayerId(0);
    let game = GameplayService::new(Seed(1));
    let market = w.tribute_market(p).unwrap();
    let mut realm = Realm::default();
    let mut seat = Seat {
        share: 100,
        ..Seat::default()
    };
    let mut next = 0;
    let threshold = view::stock(&w, p)[1] - 100;
    let sale = Call {
        tool: "market".into(),
        actor: format!("Market {}", market.0),
        item: "Wood".into(),
        threshold,
        ..Call::default()
    };
    let mut pending = Vec::new();
    for _ in 0..2 {
        seat.apply("MasterOfCoin", sale.clone(), &mut realm, &mut next);
        seat.dispatch(&game, &w, p, "MasterOfCoin", &realm.held, &mut pending);
    }
    assert_eq!(pending.len(), 1);
    let order = pending.pop().unwrap();
    assert_eq!(
        super::super::commands::apply(&mut w, p, order.command.action),
        CommandResult::Accepted
    );
    seat.dispatch(&game, &w, p, "MasterOfCoin", &realm.held, &mut pending);
    assert!(pending.is_empty());
    assert_eq!(view::stock(&w, p)[1], threshold);
    assert_eq!(seat.orders[1].status, "refused: threshold not reached");
}
