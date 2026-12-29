use crate::{
    config::PEACE_SECONDS,
    tests::{
        fake::{FakeWorld, base, building, enemy, soldier},
        play::{play, play_fresh},
    },
};
use aoe_sdk::{
    BuildingKind, DealAction, DealClauses, DealTerms, DiplomacyView, EntityId, OpenDeal, Order,
    PlayerId, UnitKind,
};

fn besieged() -> FakeWorld {
    let (units, mut buildings) = base(5);
    buildings[0].garrison.push((120, UnitKind::King, 50, 50));
    buildings.push(building(501, BuildingKind::TownCenter, (60, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.diplomacy = Some(DiplomacyView {
        met: vec![PlayerId(1)],
        ..Default::default()
    });
    let mut attacker = enemy(600, UnitKind::Militia, (51, 55));
    attacker.attack_target = Some(500);
    world.enemies.push(attacker);
    world
}

fn deals(orders: &[Order]) -> Vec<&DealAction> {
    orders
        .iter()
        .filter_map(|order| match order {
            Order::Deal {
                player: PlayerId(1),
                action,
            } => Some(action),
            _ => None,
        })
        .collect()
}

#[test]
fn the_weaker_realm_offers_a_spare_town_to_its_attacker_once() {
    let mut world = besieged();
    let (mut brain, first) = play_fresh(&world);
    let actions = deals(&first.orders);
    let [DealAction::Offer(terms)] = actions.as_slice() else {
        panic!("{actions:?}")
    };
    assert_eq!(terms.give.domains, [EntityId(501)]);
    assert_eq!(terms.truce_seconds, PEACE_SECONDS);
    assert!(deals(&play(&world, &mut brain, &[]).orders).is_empty());
    world
        .units
        .extend([soldier(101, (49, 50)), soldier(102, (55, 50))]);
    assert!(deals(&play_fresh(&world).1.orders).is_empty());
    world.enemies[0].attack_target = None;
    world.units.retain(|u| u.id < 101);
    assert!(deals(&play_fresh(&world).1.orders).is_empty());
}

fn response(world: &mut FakeWorld, terms: DealTerms, domain_counts: [u32; 2]) -> DealAction {
    world.diplomacy.as_mut().unwrap().offers = vec![OpenDeal {
        id: 7,
        from: PlayerId(1),
        to: PlayerId(0),
        terms,
        seconds_left: 45,
        domain_counts,
    }];
    let (_, out) = play_fresh(world);
    let actions = deals(&out.orders);
    assert_eq!(actions.len(), 1);
    actions[0].clone()
}

#[test]
fn terms_are_valued_from_the_receivers_side_and_short_peace_does_not_buy_a_town() {
    let mut world = besieged();
    let accept = DealAction::Accept { offer: 7 };
    let refuse = DealAction::Refuse { offer: 7 };
    let mut terms = DealTerms {
        want: DealClauses {
            domains: vec![EntityId(501)],
            ..Default::default()
        },
        truce_seconds: 1,
        ..Default::default()
    };
    assert_eq!(response(&mut world, terms.clone(), [0, 1]), refuse);
    terms.truce_seconds = PEACE_SECONDS;
    assert_eq!(response(&mut world, terms.clone(), [0, 1]), accept);
    world.enemies.clear();
    assert_eq!(response(&mut world, terms.clone(), [0, 1]), refuse);
    terms.give.provinces.push(EntityId(550));
    assert_eq!(response(&mut world, terms.clone(), [3, 1]), accept);
    terms.want.resources[0] = u32::MAX;
    terms.give.resources[1] = u32::MAX;
    assert_eq!(response(&mut world, terms, [3, 1]), refuse);
}

#[test]
fn a_realm_that_is_not_losing_gives_no_peace_away() {
    let mut world = besieged();
    let refuse = DealAction::Refuse { offer: 7 };
    let alliance = DealTerms {
        stance: Some(aoe_sdk::DiplomaticStance::Ally),
        ..Default::default()
    };
    // Not for nothing, and not for a payment in the middle of a fight.
    assert_eq!(response(&mut world, alliance.clone(), [0, 0]), refuse);
    let mut paid = alliance.clone();
    paid.give.resources = [10_000; 4];
    assert_eq!(response(&mut world, paid.clone(), [0, 0]), refuse);
    world.enemies.clear();
    let truce = DealTerms {
        truce_seconds: PEACE_SECONDS,
        ..Default::default()
    };
    assert_eq!(response(&mut world, truce.clone(), [0, 0]), refuse);
    assert_eq!(response(&mut world, alliance, [0, 0]), refuse);
    assert_eq!(
        response(&mut world, paid, [0, 0]),
        DealAction::Accept { offer: 7 }
    );
}
