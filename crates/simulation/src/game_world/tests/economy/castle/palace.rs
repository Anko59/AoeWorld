//! The Palace (the Wonder, #1973) and its six council seats: trained there for 1000 gold, at
//! most one of each role per player, sitting inside for good and dying with the Palace.
use super::*;
use crate::{Age, Stockpile, Tech};
use aoe_core::{AlertKind, AlertRole, TileRect};

const SEATS: [UnitKind; 6] = [
    UnitKind::Chancellor,
    UnitKind::Marshal,
    UnitKind::Admiral,
    UnitKind::Spymaster,
    UnitKind::HighChaplain,
    UnitKind::MasterOfCoin,
];

fn castle_age_realm() -> (GameWorld, EntityId, EntityId) {
    let (mut w, _, tc) = village();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.researched = Tech::FeudalAge.bit() | Tech::CastleAge.bit();
    p.stockpile = Stockpile {
        food: 20_000,
        wood: 20_000,
        gold: 20_000,
        stone: 20_000,
    };
    p.population_cap = 200;
    let palace = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Wonder,
            TileRect::from_xywh(110, 64, 5, 5),
            true,
        )
        .unwrap();
    (w, tc, palace)
}

fn gold(w: &GameWorld) -> u32 {
    w.player_economy(PlayerId(0)).unwrap().stockpile.gold
}

fn seats(w: &GameWorld, palace: EntityId) -> Vec<UnitKind> {
    w.building(palace)
        .unwrap()
        .garrison
        .iter()
        .map(|g| g.unit.kind)
        .collect()
}

fn seat_all(w: &mut GameWorld, palace: EntityId) {
    for kind in SEATS {
        w.issue_train(PlayerId(0), palace, kind).unwrap();
    }
    advance(w, 6 * 60 * w.config().tick_hz);
}

#[test]
fn the_palace_is_a_castle_age_wonder_of_a_thousand_of_wood_stone_and_gold() {
    let rules = BuildingKind::Wonder.rules();
    assert_eq!(rules.age, Age::Castle);
    assert_eq!(
        (rules.cost.wood, rules.cost.stone, rules.cost.gold),
        (1000, 1000, 1000)
    );
    assert_eq!(rules.trainable, SEATS);
    let (mut w, ..) = castle_age_realm();
    w.update_observer(
        EntityId(9000),
        Some((PlayerId(0), TileCoord::new(71, 71), 12)),
    );
    let builder = w.units().find(|u| u.kind == UnitKind::Villager).unwrap().id;
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    w.issue_build(
        PlayerId(0),
        &[builder],
        BuildingKind::Wonder,
        TileCoord::new(69, 69),
        false,
    )
    .unwrap();
    let after = w.player_economy(PlayerId(0)).unwrap().stockpile;
    assert_eq!(
        (
            before.wood - after.wood,
            before.stone - after.stone,
            before.gold - after.gold
        ),
        (1000, 1000, 1000)
    );
    let (mut dark, ..) = castle_age_realm();
    dark.economy.players.get_mut(&PlayerId(0)).unwrap().age = Age::Feudal;
    let builder = dark
        .units()
        .find(|u| u.kind == UnitKind::Villager)
        .unwrap()
        .id;
    assert_eq!(
        dark.issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::Wonder,
            TileCoord::new(69, 69),
            false
        ),
        Err(EconomyError::RequiresCastleAge)
    );
}

#[test]
fn each_seat_costs_a_thousand_gold_and_sits_inside_the_palace() {
    let (mut w, tc, palace) = castle_age_realm();
    assert_eq!(
        w.issue_train(PlayerId(0), tc, UnitKind::Chancellor),
        Err(EconomyError::WrongUnitKind),
        "only the Palace trains seats"
    );
    for (index, kind) in SEATS.into_iter().enumerate() {
        let before = gold(&w);
        w.issue_train(PlayerId(0), palace, kind).unwrap();
        assert_eq!(before - gold(&w), 1000, "{kind:?}");
        let ticks = 61 * w.config().tick_hz;
        advance(&mut w, ticks);
        assert_eq!(seats(&w, palace).len(), index + 1, "{kind:?} sits down");
    }
    let mut sitting = seats(&w, palace);
    sitting.sort();
    let mut all = SEATS.to_vec();
    all.sort();
    assert_eq!(sitting, all);
}

#[test]
fn a_second_seat_of_one_role_is_refused_while_the_first_is_queued_or_sitting() {
    let (mut w, _, palace) = castle_age_realm();
    w.issue_train(PlayerId(0), palace, UnitKind::Marshal)
        .unwrap();
    let paid = gold(&w);
    assert_eq!(
        w.issue_train(PlayerId(0), palace, UnitKind::Marshal),
        Err(EconomyError::CouncillorExists),
        "queued"
    );
    assert_eq!(gold(&w), paid, "a refusal charges nothing");
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(seats(&w, palace), [UnitKind::Marshal]);
    assert_eq!(
        w.issue_train(PlayerId(0), palace, UnitKind::Marshal),
        Err(EconomyError::CouncillorExists),
        "sitting"
    );
    w.issue_train(PlayerId(0), palace, UnitKind::Admiral)
        .unwrap();
}

#[test]
fn a_seat_never_leaves_the_palace() {
    let (mut w, _, palace) = castle_age_realm();
    seat_all(&mut w, palace);
    assert_eq!(seats(&w, palace).len(), 6);
    w.issue_ungarrison(PlayerId(0), palace, None).unwrap();
    let one = w.building(palace).unwrap().garrison[0].unit.id;
    w.issue_ungarrison(PlayerId(0), palace, Some(one)).unwrap();
    advance(&mut w, 40);
    assert_eq!(seats(&w, palace).len(), 6, "ejecting releases no seat");
    let villager = w.units().find(|u| u.kind == UnitKind::Villager).unwrap().id;
    assert_eq!(
        w.issue_garrison(PlayerId(0), villager, palace),
        Err(EconomyError::WrongUnitKind),
        "the Palace holds seats only"
    );
}

#[test]
fn the_palace_falling_kills_every_seat_with_one_alert_each_and_nothing_else_changes() {
    let (mut w, tc, palace) = castle_age_realm();
    seat_all(&mut w, palace);
    let steward = {
        w.issue_train(PlayerId(0), tc, UnitKind::Steward).unwrap();
        let ticks = 40 * w.config().tick_hz;
        advance(&mut w, ticks);
        w.units()
            .find(|u| u.kind == UnitKind::Steward)
            .map(|u| u.id)
    };
    let census = w.units().filter(|u| u.hp > 0).count();
    w.remove_building(palace);
    advance(&mut w, 4);
    let killed: Vec<_> = w
        .hierarchy_alerts(PlayerId(0))
        .map(|log| log.to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.kind == AlertKind::ManagerKilled)
        .collect();
    assert_eq!(killed.len(), 6, "{killed:?}");
    let mut roles: Vec<_> = killed.iter().map(|a| a.role.unwrap().title()).collect();
    roles.sort_unstable();
    let mut expected: Vec<_> = [
        AlertRole::Chancellor,
        AlertRole::Marshal,
        AlertRole::Admiral,
        AlertRole::Spymaster,
        AlertRole::HighChaplain,
        AlertRole::MasterOfCoin,
    ]
    .iter()
    .map(|r| r.title())
    .collect();
    expected.sort_unstable();
    assert_eq!(roles, expected);
    assert!(killed[0].text.contains("Palace"), "{}", killed[0].text);
    assert_eq!(
        w.units().filter(|u| u.hp > 0).count(),
        census,
        "seats were never in the field"
    );
    assert_eq!(
        w.units().filter(|u| SEATS.contains(&u.kind)).count(),
        6,
        "six corpses"
    );
    assert!(
        w.units()
            .filter(|u| SEATS.contains(&u.kind))
            .all(|u| u.hp == 0),
        "no seat survives"
    );
    if let Some(steward) = steward {
        assert!(
            w.unit(steward).is_some_and(|u| u.hp > 0),
            "lower managers live on"
        );
    }
    // The Palace can be raised and staffed again.
    let rebuilt = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Wonder,
            TileRect::from_xywh(110, 64, 5, 5),
            true,
        )
        .unwrap();
    w.issue_train(PlayerId(0), rebuilt, UnitKind::Chancellor)
        .unwrap();
}

#[test]
fn conquering_the_owner_kills_every_seat_and_hands_over_an_empty_palace() {
    let (mut w, _, palace) = castle_age_realm();
    seat_all(&mut w, palace);
    assert_eq!(seats(&w, palace).len(), 6);
    w.transfer_conquered_buildings(PlayerId(0), PlayerId(1));
    advance(&mut w, 4);
    let killed = w
        .hierarchy_alerts(PlayerId(0))
        .map(|log| log.to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.kind == AlertKind::ManagerKilled)
        .count();
    assert_eq!(killed, 6, "one alert per seat to the old owner");
    assert!(
        w.hierarchy_alerts(PlayerId(1))
            .is_none_or(|log| log.iter().all(|a| a.kind != AlertKind::ManagerKilled)),
        "the conqueror hears nothing"
    );
    let captured = w.building(palace).unwrap();
    assert_eq!(captured.player, PlayerId(1));
    assert!(captured.garrison.is_empty(), "an empty Palace");
    assert!(
        w.units()
            .filter(|u| SEATS.contains(&u.kind))
            .all(|u| u.hp == 0),
        "no seat survives"
    );
}

#[test]
fn a_seat_completes_into_a_palace_with_no_free_tile_around_it() {
    let (mut w, _, palace) = castle_age_realm();
    for y in 58..80 {
        for x in 104..121 {
            let tile = aoe_core::TileCoord::new(x, y);
            if !TileRect::from_xywh(110, 64, 5, 5).contains(tile) {
                w.economy.blocked_tiles.insert(tile);
            }
        }
    }
    w.issue_train(PlayerId(0), palace, UnitKind::Chancellor)
        .unwrap();
    let ticks = 2 * 60 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(seats(&w, palace), [UnitKind::Chancellor]);
}
