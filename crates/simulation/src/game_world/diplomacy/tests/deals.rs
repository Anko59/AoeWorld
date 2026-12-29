use super::*;
use aoe_core::{DEAL_SECONDS, DealAction::*, DealClauses, DealOutcome, DealTerms};

fn offer(w: &mut GameWorld, terms: DealTerms) -> u32 {
    w.deal_order(FIRST, SECOND, Offer(terms)).unwrap();
    let ours = w.open_deals(FIRST).next().unwrap();
    assert_eq!(Some(&ours), w.open_deals(SECOND).next().as_ref());
    assert_eq!(w.open_deals(PlayerId(3)).count(), 0);
    ours.id
}

fn peace() -> DealTerms {
    DealTerms {
        truce_seconds: 300,
        ..Default::default()
    }
}

fn reload(w: &mut GameWorld) -> GameWorld {
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    loaded
}

fn outcome(w: &GameWorld) -> DealOutcome {
    let last = w.diplomacy_log(FIRST).last().unwrap();
    assert_eq!(Some(last), w.diplomacy_log(SECOND).last());
    let DiplomacyMessage::Notice(DiplomacyNotice::Deal { outcome, .. }) = last.message else {
        panic!("missing deal notice")
    };
    outcome
}

#[test]
fn a_counter_has_a_new_identity_and_only_the_recipient_can_accept() {
    let mut w = world();
    let id = offer(&mut w, peace());
    assert!(w.deal_order(FIRST, SECOND, Offer(peace())).is_err());
    assert!(w.deal_order(FIRST, SECOND, Accept { offer: id }).is_err());
    assert!(w.deal_order(SECOND, FIRST, Withdraw { offer: id }).is_err());
    let terms = DealTerms {
        stance: Some(DiplomaticStance::Neutral),
        ..peace()
    };
    w.deal_order(SECOND, FIRST, Offer(terms)).unwrap();
    assert_eq!(outcome(&w), DealOutcome::Countered);
    let next = w.open_deals(SECOND).next().unwrap().id;
    assert_ne!(id, next);
    assert!(w.deal_order(FIRST, SECOND, Accept { offer: id }).is_err());
    assert_eq!(w.open_deals(SECOND).count(), 1);
    let mut loaded = reload(&mut w);
    for game in [&mut w, &mut loaded] {
        game.deal_order(FIRST, SECOND, Accept { offer: next })
            .unwrap();
        assert_eq!(outcome(game), DealOutcome::Accepted);
        assert!(
            game.deal_order(FIRST, SECOND, Accept { offer: next })
                .is_err()
        );
        assert_eq!(game.open_deals(SECOND).count(), 0);
        assert_eq!(
            game.diplomatic_stance(FIRST, SECOND),
            DiplomaticStance::Neutral
        );
        assert_eq!(
            game.diplomatic_stance(SECOND, FIRST),
            DiplomaticStance::Neutral
        );
        assert_eq!(game.truce_partners(SECOND).collect::<Vec<_>>(), [FIRST]);
        assert_eq!(game.deals_accepted(), 1);
    }
    assert_eq!(w.canonical_hash(), loaded.canonical_hash());
}

#[test]
fn refusal_survives_reload_then_withdrawal_and_expiry_clear_both_inboxes() {
    let mut w = world();
    let id = offer(&mut w, peace());
    w.deal_order(SECOND, FIRST, Refuse { offer: id }).unwrap();
    assert_eq!(outcome(&w), DealOutcome::Refused);
    let mut w = reload(&mut w);
    assert!(w.deal_order(FIRST, SECOND, Offer(peace())).is_err());
    let span = u64::from(w.config().tick_hz) * u64::from(DEAL_SECONDS);
    for _ in 0..span {
        w.advance();
    }
    let id = offer(&mut w, peace());
    w.deal_order(FIRST, SECOND, Withdraw { offer: id }).unwrap();
    assert_eq!(outcome(&w), DealOutcome::Withdrawn);
    let id = offer(&mut w, peace());
    for _ in 1..span {
        w.advance();
    }
    assert_eq!(w.open_deals(FIRST).next().unwrap().seconds_left, 1);
    w.advance();
    assert_eq!(outcome(&w), DealOutcome::Expired);
    assert!(w.deal_order(SECOND, FIRST, Accept { offer: id }).is_err());
    for viewer in [FIRST, SECOND] {
        assert_eq!(w.open_deals(viewer).count(), 0);
    }
    assert_eq!(w.truce_until(FIRST, SECOND), None);
}

fn bank(w: &mut GameWorld, player: PlayerId) -> &mut Stockpile {
    &mut w.economy.players.get_mut(&player).unwrap().stockpile
}

fn town(w: &mut GameWorld, player: PlayerId, x: i32) -> EntityId {
    w.insert_building(
        player,
        BuildingKind::TownCenter,
        TileRect::from_xywh(x, 100, 4, 4),
        true,
    )
    .unwrap()
}

fn swap(a: EntityId, b: EntityId) -> DealTerms {
    DealTerms {
        give: DealClauses {
            domains: vec![a],
            resources: [1, 2, 3, 4],
            ..Default::default()
        },
        want: DealClauses {
            domains: vec![b],
            resources: [4, 3, 2, 1],
            ..Default::default()
        },
        stance: Some(DiplomaticStance::Ally),
        ..peace()
    }
}

fn funds(w: &mut GameWorld) {
    for player in [FIRST, SECOND] {
        *bank(w, player) = Stockpile {
            food: 10,
            wood: 10,
            gold: 10,
            stone: 10,
        };
    }
}

#[test]
fn an_exchange_moves_each_domain_once_and_settles_all_resources_both_ways() {
    let mut w = world();
    funds(&mut w);
    let a = town(&mut w, FIRST, 90);
    let b = town(&mut w, SECOND, 98);
    let left = w.spawn_villager(FIRST, at(95, 101)).unwrap();
    let right = w.spawn_villager(SECOND, at(97, 101)).unwrap();
    let id = offer(&mut w, swap(a, b));
    let mut copy = reload(&mut w);
    for game in [&mut w, &mut copy] {
        game.deal_order(SECOND, FIRST, Accept { offer: id })
            .unwrap();
        assert_eq!(game.counters()["domains_traded"], 2);
        assert_eq!(game.counters()["domains_captured"], 0);
        assert_eq!(game.building(a).unwrap().player, SECOND);
        assert_eq!(game.building(b).unwrap().player, FIRST);
        assert_eq!(game.unit(left).unwrap().player, SECOND);
        assert_eq!(game.unit(right).unwrap().player, FIRST);
        assert_eq!(
            *bank(game, FIRST),
            Stockpile {
                food: 13,
                wood: 11,
                gold: 9,
                stone: 7
            }
        );
        assert_eq!(
            *bank(game, SECOND),
            Stockpile {
                food: 7,
                wood: 9,
                gold: 11,
                stone: 13
            }
        );
        assert_eq!(
            game.diplomatic_stance(FIRST, SECOND),
            DiplomaticStance::Ally
        );
        assert_eq!(
            game.diplomacy_events()
                .iter()
                .filter(|e| matches!(e.kind, DiplomacyEventKind::Land { .. }))
                .count(),
            2
        );
        assert!(game.truce_until(FIRST, SECOND).is_some());
    }
    assert_eq!(w.canonical_hash(), copy.canonical_hash());
}

#[test]
fn a_fallen_seat_or_empty_treasury_on_either_side_changes_nothing_else() {
    for fault in 0..4 {
        let mut w = world();
        funds(&mut w);
        let a = town(&mut w, FIRST, 90);
        let b = town(&mut w, SECOND, 96);
        let id = offer(&mut w, swap(a, b));
        match fault {
            0 => bank(&mut w, FIRST).wood = 0,
            1 => bank(&mut w, SECOND).gold = 0,
            2 => {
                w.transfer_domain(b, FIRST, &mut Vec::new()).unwrap();
            }
            _ => bank(&mut w, SECOND).stone = u32::MAX,
        }
        let before = [*bank(&mut w, FIRST), *bank(&mut w, SECOND)];
        assert!(w.deal_order(SECOND, FIRST, Accept { offer: id }).is_err());
        assert_eq!(before, [*bank(&mut w, FIRST), *bank(&mut w, SECOND)]);
        assert_eq!(w.building(a).unwrap().player, FIRST);
        assert_eq!(
            w.building(b).unwrap().player,
            if fault == 2 { FIRST } else { SECOND }
        );
        assert_eq!(w.diplomatic_stance(FIRST, SECOND), DiplomaticStance::Enemy);
        assert!(w.diplomacy_events().is_empty());
        assert_eq!(outcome(&w), DealOutcome::Invalidated);
        assert_eq!(w.deals_accepted(), 0);
        assert_eq!(w.counters()["domains_traded"], 0);
    }
}

#[test]
fn the_king_moving_in_cancels_a_sale_and_seats_respect_sight() {
    let mut w = world();
    let seat = town(&mut w, FIRST, 90);
    let foe = w.player_building_ids(SECOND)[0];
    w.deal_order(FIRST, SECOND, Seats).unwrap();
    assert!(w.listed_seats(FIRST).unwrap().1.is_empty());
    let mut terms = peace();
    terms.want.domains.push(foe);
    assert!(w.deal_order(FIRST, SECOND, Offer(terms.clone())).is_err());
    terms.want.domains.clear();
    terms.give.domains.push(seat);
    let id = offer(&mut w, terms.clone());
    w.deal_order(SECOND, FIRST, Seats).unwrap();
    let listed = w.listed_seats(SECOND).unwrap().1;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, seat);
    let king = w
        .spawn_kind(FIRST, crate::UnitKind::King, at(89, 101))
        .unwrap();
    assert!(w.shelter_restored(king, seat, Default::default()));
    assert_eq!(w.king(FIRST), Some((king, Some(seat))));
    assert!(w.deal_order(SECOND, FIRST, Accept { offer: id }).is_err());
    assert_eq!(w.building(seat).unwrap().player, FIRST);
    assert!(w.deal_order(FIRST, SECOND, Offer(terms)).is_err());
    w.advance();
    w.deal_order(FIRST, FIRST, Seats).unwrap();
    assert!(
        !w.listed_seats(FIRST)
            .unwrap()
            .1
            .iter()
            .any(|s| s.id == seat)
    );
}

#[test]
fn truces_and_new_offers_on_the_same_pair_expire_independently_at_their_deadlines() {
    let mut w = world();
    let id = offer(&mut w, peace());
    w.deal_order(SECOND, FIRST, Accept { offer: id }).unwrap();
    let start = w.truce_until(FIRST, SECOND).unwrap();
    w.agree_truce(SECOND, FIRST, start + 20).unwrap();
    let war = DealTerms {
        stance: Some(DiplomaticStance::Enemy),
        ..Default::default()
    };
    assert!(w.deal_order(FIRST, SECOND, Offer(war.clone())).is_err());
    offer(&mut w, peace());
    let mut restored = reload(&mut w);
    restored.tick.0 = start;
    restored.advance();
    assert!(restored.open_deals(SECOND).next().is_none());
    assert_eq!(restored.truce_until(FIRST, SECOND), Some(start + 20));
    restored.tick.0 = start + 19;
    restored.advance();
    assert!(restored.truce_partners(SECOND).next().is_none());
    let id = offer(&mut restored, war);
    restored
        .deal_order(SECOND, FIRST, Accept { offer: id })
        .unwrap();
    assert!(restored.at_war(FIRST, SECOND));
}

#[test]
fn a_kingdom_falling_ends_all_of_its_negotiations_and_only_its_own() {
    let mut w = world();
    let third = PlayerId(2);
    town(&mut w, third, 120);
    w.introduce(FIRST, third);
    w.introduce(SECOND, third);
    let king = w
        .spawn_kind(SECOND, crate::UnitKind::King, at(189, 30))
        .unwrap();
    let soldier = w.spawn_militia(FIRST, at(188, 30)).unwrap();
    let id = offer(&mut w, peace());
    w.deal_order(SECOND, third, Offer(peace())).unwrap();
    w.deal_order(FIRST, third, Offer(peace())).unwrap();
    w.resolve_hit(
        (soldier, FIRST),
        king,
        10000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    w.advance();
    assert_eq!(w.surrendered_to(SECOND), Some(FIRST));
    assert_eq!(w.open_deals(SECOND).count(), 0);
    assert_eq!(w.open_deals(FIRST).count(), 1);
    assert_eq!(w.open_deals(third).next().unwrap().from, FIRST);
    assert!(w.deal_order(SECOND, FIRST, Accept { offer: id }).is_err());
    assert_eq!(w.truce_until(FIRST, SECOND), None);
}

#[test]
fn the_sender_cannot_probe_the_receivers_funds_and_no_change_is_lost_on_failure() {
    let mut w = world();
    funds(&mut w);
    let mut terms = DealTerms::default();
    terms.give.resources[1] = 4;
    terms.want.resources[2] = 11;
    let id = offer(&mut w, terms.clone());
    let before = *bank(&mut w, FIRST);
    assert!(w.deal_order(SECOND, FIRST, Accept { offer: id }).is_err());
    assert_eq!(outcome(&w), DealOutcome::Invalidated);
    assert_eq!(*bank(&mut w, FIRST), before);
    bank(&mut w, SECOND).gold = 11;
    let id = offer(&mut w, terms);
    w.deal_order(SECOND, FIRST, Accept { offer: id }).unwrap();
    assert_eq!(bank(&mut w, SECOND).gold, 0);
    assert_eq!(bank(&mut w, FIRST).gold, 21);
    assert_eq!(bank(&mut w, SECOND).wood, 14);
    assert_eq!(bank(&mut w, FIRST).wood, 6);
    assert_eq!(w.diplomacy_events().len(), 1);
    assert_eq!(
        w.diplomacy_events()[0].kind,
        DiplomacyEventKind::Deal { offer: id }
    );
}

#[test]
fn two_hundred_realms_only_receive_their_own_offers_and_due_events() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_limits(crate::WorldLimits::for_match(200));
    for seat in 0..200 {
        let x = 5 + i32::from(seat % 20) * 12;
        let y = 5 + i32::from(seat / 20) * 12;
        w.insert_building(
            PlayerId(seat),
            BuildingKind::TownCenter,
            TileRect::from_xywh(x, y, 4, 4),
            true,
        )
        .unwrap();
    }
    for i in 0..100 {
        w.introduce(PlayerId(i), PlayerId(i + 100));
        w.deal_order(PlayerId(i), PlayerId(i + 100), Offer(peace()))
            .unwrap();
    }
    for i in 0..100 {
        let (a, b) = (PlayerId(i), PlayerId(i + 100));
        assert_eq!(w.open_deals(a).count(), 1);
        let id = w.open_deals(b).next().unwrap().id;
        assert_eq!(w.open_deals(a).next().unwrap().id, id);
        if i % 2 == 0 {
            w.deal_order(b, a, Accept { offer: id }).unwrap();
        }
    }
    assert_eq!(w.counters()["deals_accepted"], 50);
    assert_eq!(w.counters()["domains_traded"], 0);
    assert_eq!(w.counters()["truces_started"], 50);
    w.tick.0 = u64::from(w.config().tick_hz) * u64::from(DEAL_SECONDS) - 1;
    w.advance();
    for i in 0..200 {
        let viewer = PlayerId(i);
        assert!(w.open_deals(viewer).next().is_none());
        let signed = i % 2 == 0;
        assert_eq!(w.truce_partners(viewer).count(), usize::from(signed));
        let result = if signed {
            DealOutcome::Accepted
        } else {
            DealOutcome::Expired
        };
        assert!(matches!(
            w.diplomacy_log(viewer).last().unwrap().message,
            DiplomacyMessage::Notice(DiplomacyNotice::Deal { outcome, .. }) if outcome == result
        ));
    }
}

#[test]
fn a_new_tick_rate_keeps_seconds_of_truce_and_negotiation() {
    let mut w = world();
    w.set_tick_hz(20);
    let id = offer(&mut w, peace());
    w.deal_order(SECOND, FIRST, Accept { offer: id }).unwrap();
    offer(&mut w, peace());
    for _ in 0..60 {
        w.advance();
    }
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.set_tick_hz(10);
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(
        loaded.open_deals(SECOND).next().unwrap().seconds_left,
        DEAL_SECONDS - 3
    );
    assert_eq!(loaded.truce_until(FIRST, SECOND), Some(3000));
    assert_eq!(loaded.tick().0, 30);
    assert_eq!(loaded.deals_accepted(), 1);
}

#[test]
fn an_intervening_truce_vetoes_an_older_war_deal_before_money_moves() {
    let mut w = world();
    funds(&mut w);
    let mut war = DealTerms {
        stance: Some(DiplomaticStance::Enemy),
        ..Default::default()
    };
    war.give.resources[0] = 5;
    let id = offer(&mut w, war);
    w.agree_truce(FIRST, SECOND, 100).unwrap();
    assert_eq!(
        w.deal_order(SECOND, FIRST, Accept { offer: id }),
        Err(EconomyError::DiplomacyTruce)
    );
    assert_eq!(outcome(&w), DealOutcome::Invalidated);
    assert_eq!(w.truce_until(FIRST, SECOND), Some(100));
    assert_eq!(bank(&mut w, FIRST).food, 10);
    assert_eq!(bank(&mut w, SECOND).food, 10);
    assert_eq!(w.deals_accepted(), 0);
}

#[test]
fn the_same_exchange_and_following_ticks_match_on_one_and_four_workers() {
    fn run(threads: usize) -> Vec<[u8; 32]> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                funds(&mut w);
                let a = town(&mut w, FIRST, 90);
                let b = town(&mut w, SECOND, 98);
                for y in 95..110 {
                    w.spawn_villager(FIRST, at(95, y)).unwrap();
                    w.spawn_villager(SECOND, at(97, y)).unwrap();
                }
                let id = offer(&mut w, swap(a, b));
                let mut hashes = vec![w.canonical_hash()];
                w.advance();
                w.deal_order(SECOND, FIRST, Accept { offer: id }).unwrap();
                for _ in 0..50 {
                    w.advance();
                    hashes.push(w.canonical_hash());
                }
                hashes
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn another_realm_lists_and_is_asked_for_its_capital_like_any_town() {
    let mut w = world();
    let foe = w.player_building_ids(SECOND)[0];
    let king = w
        .spawn_kind(SECOND, crate::UnitKind::King, at(89, 101))
        .unwrap();
    assert!(w.shelter_restored(king, foe, Default::default()));
    let centre = w.building(foe).unwrap().footprint.min;
    w.spawn_villager(FIRST, at(centre.x - 1, centre.y - 1))
        .unwrap();
    w.advance();
    w.deal_order(FIRST, SECOND, Seats).unwrap();
    assert!(w.listed_seats(FIRST).unwrap().1.iter().any(|s| s.id == foe));
    let mut terms = peace();
    terms.give.domains.push(town(&mut w, FIRST, 90));
    terms.want.domains.push(foe);
    let id = offer(&mut w, terms);
    // The owner learns it at signing: the capital never changes hands.
    assert!(w.deal_order(SECOND, FIRST, Accept { offer: id }).is_err());
    assert_eq!(w.building(foe).unwrap().player, SECOND);
}
