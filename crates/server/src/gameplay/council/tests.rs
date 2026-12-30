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
fn no_cross_role_tools_age_ups_or_unnamed_targets() {
    let game = GameplayService::new(Seed(3));
    let w = game.world.try_read().unwrap();
    let mut realm = Realm::default();
    let mut seat = Seat::default();
    let mut next = 0;
    for tool in ["raise_captain", "research", "build"] {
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
fn cancel_drops_an_uncommitted_order_and_expired_orders_are_refused() {
    let game = GameplayService::new(Seed(4));
    let mut w = game.world.try_write().unwrap();
    w.advance();
    let mut realm = Realm::default();
    let mut seat = Seat::default();
    let mut next = 0;
    for tool in ["pacify", "hold"] {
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
fn the_spymaster_can_watch_with_a_ranger_but_the_high_admiral_cannot() {
    let (mut w, _) = GameWorld::captain_demo(Seed(13)).unwrap();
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
    assert!(roles::resolve(&w, p, "HighAdmiral", &call, &places).is_err());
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

#[test]
fn reserve_limits_the_palace_share_and_rechecks_queued_purchases() {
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
    let sale = Call {
        tool: "market".into(),
        actor: format!("Market {}", market.0),
        item: "Wood".into(),
        ..Call::default()
    };
    let mut pending = Vec::new();
    seat.apply("MasterOfCoin", sale.clone(), &mut realm, &mut next);
    seat.dispatch(&game, &w, p, "MasterOfCoin", &realm.held, &mut pending);
    let order = pending.pop().unwrap();
    let before = view::stock(&w, p);
    w.issue_manager_reserve(p, None).unwrap();
    assert_eq!(view::funds(&w, p), [0; 4]);
    let recorded = serde_json::to_string(&order.command.action).unwrap();
    let result = super::super::commands::apply(&mut w, p, serde_json::from_str(&recorded).unwrap());
    assert_eq!(result, CommandResult::RejectedInsufficientResources);
    assert_eq!(view::stock(&w, p), before);
    seat.apply("MasterOfCoin", sale, &mut realm, &mut next);
    seat.dispatch(&game, &w, p, "MasterOfCoin", &realm.held, &mut pending);
    assert!(pending.is_empty());
    assert!(seat.orders.iter().any(|o| o.status == "asks"));
}
