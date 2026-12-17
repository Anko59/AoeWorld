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
        revision: 1,
        seats: vec![
            DiplomacySeat {
                player: PlayerId(1),
                name: None,
                stance: DiplomaticStance::Enemy,
                offer: AllianceOffer::Received,
            },
            DiplomacySeat {
                player: PlayerId(2),
                name: None,
                stance: DiplomaticStance::Enemy,
                offer: AllianceOffer::Sent,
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
        revision: 1,
        viewer,
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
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
        revision: 1,
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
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
        revision: 1,
        seats: [PlayerId(1), ally]
            .into_iter()
            .map(|player| DiplomacySeat {
                player,
                name: None,
                stance: DiplomaticStance::Ally,
                offer: AllianceOffer::None,
            })
            .collect(),
        markets: vec![AlliedMarket {
            player: ally,
            tile: TileCoord::new(100, 50),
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
    };
    let market = |player| AlliedMarket {
        player,
        tile: TileCoord::new(100 + i32::from(player.0), 50),
    };
    world.diplomacy = Some(DiplomacyView {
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
        revision: 1,
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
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
        revision: 1,
        seats: vec![DiplomacySeat {
            player: neutral,
            name: None,
            stance: DiplomaticStance::Neutral,
            offer: AllianceOffer::None,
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
        seats: vec![DiplomacySeat {
            player: ally,
            name: None,
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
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
fn a_worker_at_a_second_town_flees_the_local_raider_and_requests_help_there() {
    use crate::tests::fake::{enemy, under_attack};
    use crate::tests::play::play;
    use aoe_sdk::{DiplomacyMessage, TileCoord, UnitKind};

    for (attacker, first_visible) in [((151, 150), true), ((151, 151), false)] {
        let (mut units, buildings) = base(6);
        let id = units[0].id;
        units[0].x = 150;
        units[0].y = 150;
        let mut world = FakeWorld::new(units, buildings);
        let ally = PlayerId(3);
        let (mut brain, _) = play_fresh(&world);
        world.tick += 5;
        world.enemies.push(enemy(800, UnitKind::Militia, (55, 54)));
        let first = under_attack(world.buildings[0].id, Some(800), true, (55, 54));
        play(&world, &mut brain, &[first]);
        world.diplomacy = Some(DiplomacyView {
            seats: vec![DiplomacySeat {
                player: ally,
                name: None,
                stance: DiplomaticStance::Ally,
                offer: AllianceOffer::None,
            }],
            ..Default::default()
        });
        if !first_visible {
            world.enemies.clear();
        }
        world.tick += 5;
        world.enemies.push(enemy(801, UnitKind::Militia, attacker));
        let hit = under_attack(id, Some(801), false, (150, 150));
        let orders = play(&world, &mut brain, &[hit]);
        assert_eq!(brain.board.raid_tile, Some((55, 54)));
        assert!(
            orders
                .moves()
                .iter()
                .any(|&(unit, (x, _))| unit == id && x < 150)
        );
        assert!(orders.orders.contains(&Order::DiplomacyMessage {
            player: ally,
            message: DiplomacyMessage::Defend(TileCoord::new(150, 150)),
        }));
    }
}

#[test]
fn the_second_raider_is_not_an_alliance_candidate_through_an_idle_unit() {
    use crate::tests::fake::{enemy, under_attack};
    use crate::tests::play::play;
    use aoe_sdk::UnitKind;

    let (mut units, buildings) = base(6);
    let id = units[0].id;
    units[0].x = 150;
    units[0].y = 150;
    let mut world = FakeWorld::new(units, buildings);
    let (mut brain, _) = play_fresh(&world);
    world.tick += 5;
    world.enemies.push(enemy(800, UnitKind::Militia, (55, 54)));
    let first = under_attack(world.buildings[0].id, Some(800), true, (55, 54));
    play(&world, &mut brain, &[first]);
    world.tick += 5;
    world.enemies = vec![
        enemy(801, UnitKind::Militia, (151, 150)),
        enemy(802, UnitKind::Militia, (160, 150)),
    ];
    for unit in &mut world.enemies {
        unit.owner = 3;
    }
    world.enemies[0].attack_target = Some(id);
    let hit = under_attack(id, Some(801), false, (150, 150));
    let orders = play(&world, &mut brain, &[hit]);
    assert_eq!(brain.board.raid_help, Some(((150, 150), Some(3))));
    assert!(!orders.orders.contains(&Order::Diplomacy {
        player: PlayerId(3),
        stance: DiplomaticStance::Ally,
    }));
}
