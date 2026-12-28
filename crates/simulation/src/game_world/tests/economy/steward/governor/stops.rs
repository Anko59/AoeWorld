//! A Governor whose work waits says for what: on its card at once, in the messages after a while.
use super::*;
use aoe_core::{AlertKind, GovernorStop, GovernorWork, ResourceKind};

const TOWN: BuildingKind = BuildingKind::TownCenter;

fn stop(w: &GameWorld, governor: EntityId, work: GovernorWork) -> Option<GovernorStop> {
    w.governor_card(governor).unwrap().stops[work as usize]
}

fn messages(w: &GameWorld, kind: AlertKind, about: &str) -> Vec<String> {
    w.hierarchy_alerts(P0)
        .into_iter()
        .flat_map(|log| log.iter())
        .filter(|alert| alert.kind == kind && alert.text.contains(about))
        .map(|alert| alert.text.clone())
        .collect()
}

#[test]
fn missing_stone_is_on_the_card_at_once_and_in_the_messages_once() {
    let (mut w, first) = world_with_provinces([21, 22]);
    seated_steward(&mut w, first);
    let governor = governor_at(&mut w, first);
    w.economy.players.get_mut(&P0).unwrap().stockpile.stone = 0;
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    let short = Some(GovernorStop::Short(ResourceKind::Stone));
    assert_eq!(stop(&w, governor, GovernorWork::TownCenter), short);
    let castle = Some(GovernorStop::NoCastle);
    assert_eq!(stop(&w, governor, GovernorWork::Vassal), castle);
    let told = |w: &GameWorld| messages(w, AlertKind::ManagerWaits, "build a Town Center");
    assert!(told(&w).is_empty(), "a short wait is not worth a message");
    advance(&mut w, 200 * hz);
    let texts = told(&w);
    assert_eq!(texts.len(), 1, "{texts:?}");
    assert!(texts[0].contains("province 21"), "{texts:?}");
    assert!(texts[0].contains("not enough stone"), "{texts:?}");

    w.issue_governor_order(P0, governor, GovernorOrder::Focus([0, 100, 0, 0]))
        .unwrap();
    advance(&mut w, 70 * hz);
    assert_eq!(told(&w).len(), 1, "a new mix must not repeat the warning");

    let cost = w.building_cost(P0, TOWN).stone;
    w.economy.players.get_mut(&P0).unwrap().stockpile.stone = cost;
    advance(&mut w, 10 * hz);
    assert_eq!(w.governor_centres_funded(), 1);
    assert_eq!(stop(&w, governor, GovernorWork::TownCenter), None);
}

#[test]
fn money_kept_for_an_order_is_named_and_the_order_says_why_it_waits() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let castle = castle_in_second_province(&mut w);
    let other = governor_at(&mut w, castle);
    seated_steward(&mut w, first);
    let governor = governor_at(&mut w, first);
    // No land of the other province lies near that place.
    w.issue_governor_order(P0, other, GovernorOrder::FoundTown(TileCoord::new(1, 1)))
        .unwrap();
    let cost = w.building_cost(P0, TOWN);
    let stock = &mut w.economy.players.get_mut(&P0).unwrap().stockpile;
    stock.wood = cost.wood;
    stock.stone = cost.stone;
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    assert_eq!(
        stop(&w, other, GovernorWork::TownCenter),
        Some(GovernorStop::NoGround)
    );
    let refused = messages(&w, AlertKind::OrderRefused, "province 22");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("no free ground"), "{refused:?}");
    assert_eq!(
        stop(&w, governor, GovernorWork::TownCenter),
        Some(GovernorStop::Kept(ResourceKind::Wood))
    );
}

#[test]
fn a_paid_steward_without_a_house_says_so() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let governor = governor_at(&mut w, first);
    let realm = w.economy.players.get_mut(&P0).unwrap();
    realm.population_cap = realm.population_used;
    let hz = tick_hz(&w);
    advance(&mut w, 20 * hz);
    assert_eq!(
        stop(&w, governor, GovernorWork::Steward),
        Some(GovernorStop::Population)
    );
    let at = w.building(first).unwrap().footprint.min;
    w.issue_governor_order(P0, governor, GovernorOrder::TrainSteward(at))
        .unwrap();
    advance(&mut w, 2 * hz);
    assert_eq!(messages(&w, AlertKind::OrderDone, "province 21").len(), 1);
    assert!(messages(&w, AlertKind::OrderRefused, "province 21").is_empty());
}

#[test]
fn a_town_ordered_behind_a_wall_is_founded_on_the_open_side() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let governor = governor_at(&mut w, first);
    let at = TileCoord::new(60, 170);
    fixture::survey(&mut w, P0, at, 40);
    let (left, top, right, bottom) = (57, 167, 68, 178);
    for x in left..=right {
        for y in top..=bottom {
            if x == left || x == right || y == top || y == bottom {
                let tile = TileRect::from_xywh(x, y, 1, 1);
                w.insert_building(P0, BuildingKind::StoneWall, tile, true)
                    .unwrap();
            }
        }
    }
    w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(at))
        .unwrap();
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    let town = w
        .player_buildings_of(P0, TOWN)
        .find(|b| !b.is_complete())
        .expect("the ground beside the wall is free and in reach");
    let min = town.footprint.min;
    assert!(
        min.x > right || min.x + 4 <= left || min.y > bottom || min.y + 4 <= top,
        "{min:?}"
    );
    assert!(w.economy.builders.assigned_count(town.id) > 0);
}
