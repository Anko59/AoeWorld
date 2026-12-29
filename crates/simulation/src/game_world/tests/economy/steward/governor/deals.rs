use super::*;
use aoe_core::{DealAction::*, DealTerms};

#[test]
fn the_whole_province_passes_with_its_governor_and_a_changed_province_needs_new_terms() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let second = second_town_center(&mut w);
    let governor = governor_at(&mut w, second);
    let other = PlayerId(1);
    w.place_town_center(other, TileCoord::new(220, 210))
        .unwrap();
    w.introduce(P0, other);
    let mut terms = DealTerms {
        truce_seconds: 300,
        ..Default::default()
    };
    terms.give.provinces.push(governor);
    w.deal_order(P0, other, Offer(terms.clone())).unwrap();
    let offer = w.open_deals(other).next().unwrap();
    let castle = castle_in_second_province(&mut w);
    assert!(w.deal_order(other, P0, Accept { offer: offer.id }).is_err());
    assert_eq!(w.truce_until(P0, other), None);
    assert_eq!(w.province_rule(2), ProvinceRule::Governed(P0));

    let mut overlap = terms.clone();
    overlap.give.domains.push(castle);
    assert!(w.deal_order(P0, other, Offer(overlap)).is_err());
    w.deal_order(P0, other, Offer(terms)).unwrap();
    let offer = w.open_deals(other).next().unwrap();
    assert_eq!(offer.domain_counts, [2, 0]);
    w.deal_order(other, P0, Accept { offer: offer.id }).unwrap();
    assert_eq!(w.counters()["domains_traded"], 2);
    assert_eq!(w.province_governor(other, 2), Some(governor));
    assert_eq!(w.province_rule(2), ProvinceRule::Governed(other));
    assert_eq!(w.building(first).unwrap().player, P0);
    for id in [second, castle] {
        assert_eq!(w.building(id).unwrap().player, other);
    }
    assert!(w.truce_until(P0, other).is_some());
}

#[test]
fn a_counter_can_request_the_other_realms_disclosed_province_under_fog() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let second = second_town_center(&mut w);
    let governor = governor_at(&mut w, second);
    let castle = castle_in_second_province(&mut w);
    let other = PlayerId(1);
    let nearby = w.place_town_center(other, TileCoord::new(156, 90)).unwrap();
    w.deal_order(other, P0, Seats).unwrap();
    let (_, list) = w.listed_seats(other).unwrap();
    assert!(list.iter().any(|s| s.id == second && s.governor.is_none()));
    assert!(!list.iter().any(|s| s.id == castle));
    // Who lives in a town is told to its owner alone.
    assert!(list.iter().all(|s| s.people.is_none()));
    w.deal_order(P0, P0, Seats).unwrap();
    let (_, own) = w.listed_seats(P0).unwrap();
    assert!(own.iter().all(|s| s.people.is_some()));
    let mut counter = DealTerms {
        truce_seconds: 600,
        ..Default::default()
    };
    counter.want.provinces.push(governor);
    assert!(w.deal_order(other, P0, Offer(counter.clone())).is_err());
    let mut terms = DealTerms {
        truce_seconds: 300,
        ..Default::default()
    };
    terms.give.provinces.push(governor);
    w.deal_order(P0, other, Offer(terms)).unwrap();
    w.deal_order(other, P0, Offer(counter)).unwrap();
    let offer = w.open_deals(P0).next().unwrap();
    assert_eq!(offer.domain_counts, [0, 2]);
    w.deal_order(P0, other, Accept { offer: offer.id }).unwrap();
    assert_eq!(w.province_governor(other, 2), Some(governor));
    assert_eq!(w.building(first).unwrap().player, P0);
    for id in [nearby, second, castle] {
        assert_eq!(w.building(id).unwrap().player, other);
    }
}
