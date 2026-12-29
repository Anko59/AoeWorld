#[path = "deals.rs"]
mod deals;

use crate::tests::{
    fake::{FakeWorld, base},
    play::play_fresh,
};
use aoe_sdk::{AllianceOffer, DiplomacySeat, DiplomacyView, DiplomaticStance, Order, PlayerId};

#[test]
fn brain_accepts_an_incoming_alliance_through_the_ordinary_order_path() {
    let (units, buildings) = base(6);
    let mut world = FakeWorld::new(units, buildings);
    world.diplomacy = Some(DiplomacyView {
        met: vec![PlayerId(1), PlayerId(2)],
        revision: 1,
        seats: vec![
            DiplomacySeat {
                player: PlayerId(1),
                name: None,
                stance: DiplomaticStance::Enemy,
                offer: AllianceOffer::Received,
                truce_seconds: 0,
            },
            DiplomacySeat {
                player: PlayerId(2),
                name: None,
                stance: DiplomaticStance::Enemy,
                offer: AllianceOffer::Sent,
                truce_seconds: 0,
            },
        ],
        ..DiplomacyView::default()
    });
    let (_, recorder) = play_fresh(&world);
    let offers: Vec<_> = recorder
        .orders
        .iter()
        .filter_map(|order| match order {
            Order::Diplomacy {
                player,
                stance: DiplomaticStance::Ally,
            } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(offers, [PlayerId(1)]);
}

#[test]
fn brain_dispatches_soldiers_to_a_defence_request_and_replies() {
    use aoe_sdk::{DiplomacyEntry, DiplomacyMessage, TileCoord, UnitKind};
    let (mut units, buildings) = base(6);
    let mut soldier = units[0].clone();
    soldier.id = 900;
    soldier.kind = UnitKind::Militia;
    soldier.military = true;
    units.push(soldier);
    let mut world = FakeWorld::new(units, buildings);
    let ally = PlayerId(1);
    let viewer = PlayerId(0);
    let at = TileCoord::new(41, 42);
    world.diplomacy = Some(DiplomacyView {
        met: vec![ally],
        revision: 1,
        viewer,
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        log: vec![DiplomacyEntry {
            id: 1,
            from: ally,
            to: viewer,
            message: DiplomacyMessage::Defend(at),
        }],
        ..Default::default()
    });
    let (mut brain, recorder) = play_fresh(&world);
    let mission = recorder.orders.iter().position(|order| matches!(order, Order::FormationMove { units, to, attack_move: true, .. } if *to == at && units.iter().any(|id| id.0 == 900))).expect("defending formation");
    let answer = Order::DiplomacyMessage {
        player: ally,
        message: DiplomacyMessage::Reply {
            request: 1,
            accepted: true,
        },
    };
    assert!(!recorder.orders.contains(&answer));
    let recorder = crate::tests::play::play(
        &world,
        &mut brain,
        &[aoe_sdk::Event::OrderResult {
            sequence: mission as u64 + 1,
            result: aoe_sdk::CommandResult::Accepted,
        }],
    );
    assert!(recorder.orders.contains(&answer));
}

#[test]
fn threatened_brain_asks_a_known_ally_to_defend_or_offers_a_new_alliance() {
    use aoe_sdk::{DiplomacyMessage, TileCoord};
    let (units, buildings) = base(6);
    let home = buildings[0].center();
    let mut world = FakeWorld::new(units, buildings);
    let ally = PlayerId(1);
    let enemy = PlayerId(2);
    world.diplomacy = Some(DiplomacyView {
        met: vec![ally, enemy],
        ..Default::default()
    });
    world.enemies = vec![
        crate::view::Unit {
            mine: false,
            owner: enemy.0,
            attack_target: Some(1),
            ..crate::tests::fake::soldier(800, home)
        },
        crate::view::Unit {
            mine: false,
            owner: ally.0,
            ..crate::tests::fake::soldier(801, home)
        },
    ];
    let (_, recorder) = play_fresh(&world);
    assert!(recorder.orders.contains(&Order::Diplomacy {
        player: ally,
        stance: DiplomaticStance::Ally,
    }));

    world.enemies.pop();
    world.diplomacy = Some(DiplomacyView {
        met: vec![ally],
        revision: 1,
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        ..Default::default()
    });
    let (_, recorder) = play_fresh(&world);
    assert!(recorder.orders.contains(&Order::DiplomacyMessage {
        player: ally,
        message: DiplomacyMessage::Defend(TileCoord::new(home.0, home.1)),
    }));
}

#[test]
fn a_rival_in_contact_gets_a_challenge_once_and_a_distant_rival_gets_none() {
    use aoe_sdk::{DiplomacyMessage, DiplomacyNotice};
    let (units, buildings) = base(6);
    let home = buildings[0].center();
    let mut world = FakeWorld::new(units, buildings);
    world.diplomacy = Some(DiplomacyView {
        met: vec![PlayerId(1), PlayerId(2)],
        ..Default::default()
    });
    world.enemies = [(1, home), (2, (home.0 + 100, home.1))]
        .map(|(owner, at)| crate::view::Unit {
            mine: false,
            owner,
            ..crate::tests::fake::soldier(800 + u32::from(owner), at)
        })
        .to_vec();
    let (mut brain, first) = play_fresh(&world);
    let challenge = |player| Order::DiplomacyMessage {
        player: PlayerId(player),
        message: DiplomacyMessage::Notice(DiplomacyNotice::Challenge),
    };
    assert!(first.orders.contains(&challenge(1)));
    assert!(!first.orders.contains(&challenge(2)));
    let next = crate::tests::play::play(&world, &mut brain, &[]);
    assert!(!next.orders.contains(&challenge(1)));
}

#[test]
fn an_allied_market_receives_one_tribute_request_for_a_real_shortage() {
    use crate::tests::fake::building;
    use aoe_sdk::{Age, AlliedMarket, BuildingKind, DiplomacyMessage, ResourceKind, TileCoord};
    let (units, mut buildings) = base(6);
    buildings.push(building(501, BuildingKind::Market, (70, 50)));
    let mut world = FakeWorld::new(units, buildings);
    let economy = world.economy.as_mut().unwrap();
    economy.age = Age::Feudal;
    economy.wood = 0;
    economy.food = 450;
    economy.gold = 450;
    economy.stone = 450;
    let ally = PlayerId(2);
    world.diplomacy = Some(DiplomacyView {
        met: vec![ally],
        revision: 1,
        seats: [PlayerId(1), ally]
            .into_iter()
            .map(|player| DiplomacySeat {
                player,
                name: None,
                stance: DiplomaticStance::Ally,
                offer: AllianceOffer::None,
                truce_seconds: 0,
            })
            .collect(),
        markets: vec![AlliedMarket {
            player: ally,
            tile: TileCoord::new(100, 50),
            kind: BuildingKind::Market,
        }],
        ..Default::default()
    });
    let tribute = Order::DiplomacyMessage {
        player: ally,
        message: DiplomacyMessage::RequestTribute {
            resource: ResourceKind::Wood,
            amount: 100,
        },
    };
    let (mut brain, first) = play_fresh(&world);
    assert!(first.orders.contains(&tribute));
    assert!(
        !crate::tests::play::play(&world, &mut brain, &[])
            .orders
            .contains(&tribute)
    );
    world.tick += u64::from(world.tick_hz) * 200;
    world.economy.as_mut().unwrap().wood = 450;
    assert!(
        !crate::tests::play::play(&world, &mut brain, &[])
            .orders
            .contains(&tribute)
    );
}

#[test]
fn attack_and_tribute_requests_share_a_recipient_interval() {
    use crate::{
        brain::Brain,
        config::Config,
        tests::{
            fake::{building, soldier},
            play::play,
        },
    };
    use aoe_sdk::{Age, AlliedMarket, BuildingKind, DiplomacyMessage, ResourceKind, TileCoord};

    let (units, mut buildings) = base(6);
    let home = buildings[0].center();
    buildings.push(building(501, BuildingKind::Market, (70, 50)));
    let mut world = FakeWorld::new(units, buildings);
    let economy = world.economy.as_mut().unwrap();
    economy.age = Age::Feudal;
    economy.wood = 0;
    economy.food = 450;
    economy.gold = 450;
    economy.stone = 450;
    let first = PlayerId(1);
    let second = PlayerId(2);
    let enemy = PlayerId(3);
    let ally = |player| DiplomacySeat {
        player,
        name: None,
        stance: DiplomaticStance::Ally,
        offer: AllianceOffer::None,
        truce_seconds: 0,
    };
    let market = |player| AlliedMarket {
        player,
        tile: TileCoord::new(100 + i32::from(player.0), 50),
        kind: BuildingKind::Market,
    };
    world.diplomacy = Some(DiplomacyView {
        met: vec![first, second, enemy],
        seats: vec![ally(first)],
        markets: vec![market(first)],
        ..Default::default()
    });
    world.enemies.push(crate::view::Unit {
        mine: false,
        owner: enemy.0,
        ..soldier(800, (home.0 + 100, home.1))
    });
    let attacking = || {
        let mut brain = Brain::new(Config::default());
        brain.board.attacking = true;
        brain.board.attack_target = Some(800);
        brain
    };
    let attack = Order::DiplomacyMessage {
        player: first,
        message: DiplomacyMessage::AttackPlayer(enemy),
    };
    let tribute = |player| Order::DiplomacyMessage {
        player,
        message: DiplomacyMessage::RequestTribute {
            resource: ResourceKind::Wood,
            amount: 100,
        },
    };
    let mut brain = attacking();
    let orders = play(&world, &mut brain, &[]).orders;
    assert!(orders.contains(&attack));
    assert!(!orders.contains(&tribute(first)));
    let interval = u64::from(world.tick_hz) * brain.config.diplomacy_recipient_interval_seconds;
    world.tick += interval - 1;
    assert!(
        !play(&world, &mut brain, &[])
            .orders
            .contains(&tribute(first))
    );
    world.tick += 1;
    assert!(
        play(&world, &mut brain, &[])
            .orders
            .contains(&tribute(first))
    );

    let view = world.diplomacy.as_mut().unwrap();
    view.seats.push(ally(second));
    view.markets.push(market(second));
    let orders = play(&world, &mut attacking(), &[]).orders;
    assert!(orders.contains(&attack));
    assert!(!orders.contains(&tribute(first)));
    assert!(orders.contains(&tribute(second)));
}

#[test]
fn an_allied_request_holds_new_offensives() {
    use aoe_sdk::{DiplomacyEntry, DiplomacyMessage};
    let (units, buildings) = base(6);
    let mut world = FakeWorld::new(units, buildings);
    let ally = PlayerId(1);
    world.diplomacy = Some(DiplomacyView {
        met: vec![ally],
        revision: 1,
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        log: vec![DiplomacyEntry {
            id: 1,
            from: ally,
            to: PlayerId(0),
            message: DiplomacyMessage::HoldOffensive,
        }],
        ..Default::default()
    });
    let (brain, orders) = play_fresh(&world);
    assert!(orders.orders.contains(&Order::DiplomacyMessage {
        player: ally,
        message: DiplomacyMessage::Reply {
            request: 1,
            accepted: true
        },
    }));
    assert!(brain.board.cooling("allied_hold_offensive", world.tick));
}

#[test]
fn an_attack_on_our_villager_can_end_neutrality_but_nearby_fighting_cannot() {
    let (units, buildings) = base(6);
    let home = buildings[0].center();
    let victim = units[0].id;
    let mut world = FakeWorld::new(units, buildings);
    let neutral = PlayerId(1);
    world.enemies = vec![crate::view::Unit {
        owner: neutral.0,
        mine: false,
        attack_target: Some(999),
        ..crate::tests::fake::soldier(800, home)
    }];
    world.diplomacy = Some(DiplomacyView {
        met: vec![neutral],
        revision: 1,
        seats: vec![DiplomacySeat {
            player: neutral,
            name: None,
            stance: DiplomaticStance::Neutral,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        ..Default::default()
    });
    let hostility = Order::Diplomacy {
        player: neutral,
        stance: DiplomaticStance::Enemy,
    };
    let (mut brain, orders) = play_fresh(&world);
    assert!(!orders.orders.contains(&hostility));
    world.enemies[0].attack_target = Some(victim);
    let orders = crate::tests::play::play(&world, &mut brain, &[]);
    assert!(orders.orders.contains(&hostility));
}

#[test]
fn an_outmatched_camp_requests_help_once_and_a_stronger_force_does_not_request_it() {
    use crate::tests::fake::{building, enemy};
    use aoe_sdk::{BuildingKind, DiplomacyMessage, TileCoord, UnitKind};

    let (mut units, mut buildings) = base(6);
    buildings.push(building(650, BuildingKind::LumberCamp, (145, 150)));
    let at = TileCoord::new(148, 151);
    let ally = PlayerId(3);
    let mut world = FakeWorld::new(units.clone(), buildings);
    world.enemies = (0..3)
        .map(|id| enemy(800 + id, UnitKind::Spearman, (at.x, at.y + id as i32)))
        .collect();
    world.diplomacy = Some(DiplomacyView {
        met: vec![ally],
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        ..Default::default()
    });
    let request = Order::DiplomacyMessage {
        player: ally,
        message: DiplomacyMessage::Defend(at),
    };

    let (mut brain, orders) = play_fresh(&world);
    assert!(orders.orders.contains(&request));
    world.tick += 10;
    assert!(
        !crate::tests::play::play(&world, &mut brain, &[])
            .orders
            .contains(&request)
    );
    units.extend((0..4).map(|id| crate::tests::fake::soldier(900 + id, (140, 150))));
    world.units = units;
    assert!(!play_fresh(&world).1.orders.contains(&request));
}

#[test]
fn an_attack_on_a_far_town_ends_neutrality_too() {
    use crate::tests::fake::{building, soldier};
    let (units, mut buildings) = base(6);
    let town = building(501, aoe_sdk::BuildingKind::TownCenter, (200, 200));
    let at = town.center();
    buildings.push(town);
    let mut world = FakeWorld::new(units, buildings);
    let neutral = PlayerId(1);
    world.enemies = vec![crate::view::Unit {
        owner: neutral.0,
        mine: false,
        attack_target: Some(501),
        ..soldier(800, at)
    }];
    world.diplomacy = Some(DiplomacyView {
        met: vec![neutral],
        revision: 1,
        seats: vec![DiplomacySeat {
            player: neutral,
            name: None,
            stance: DiplomaticStance::Neutral,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        ..Default::default()
    });
    let (_, orders) = play_fresh(&world);
    assert!(orders.orders.contains(&Order::Diplomacy {
        player: neutral,
        stance: DiplomaticStance::Enemy,
    }));
}

#[test]
fn the_fallen_realm_gives_no_orders_even_if_a_last_decision_still_sees_its_village() {
    let (units, buildings) = base(6);
    let mut world = FakeWorld::new(units, buildings);
    world.diplomacy = Some(DiplomacyView {
        met: vec![PlayerId(1)],
        revision: 1,
        seats: vec![DiplomacySeat {
            player: PlayerId(1),
            name: None,
            stance: DiplomaticStance::Enemy,
            offer: AllianceOffer::Received,
            truce_seconds: 0,
        }],
        ..Default::default()
    });
    let (_, active) = play_fresh(&world);
    assert!(!active.orders.is_empty());
    world.diplomacy.as_mut().unwrap().defeated = true;
    let (_, defeated) = play_fresh(&world);
    assert!(defeated.orders.is_empty());
}
