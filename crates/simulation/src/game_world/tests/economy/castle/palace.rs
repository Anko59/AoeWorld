//! The Palace (the Wonder, #1973) and its six council seats: trained there for 1000 gold, at
//! most one of each role per player, sitting inside for good and dying with the Palace.
use super::*;
use crate::{Age, Stockpile, Tech};
use aoe_core::{AlertKind, TileRect};

const SEATS: [UnitKind; 6] = [
    UnitKind::Chancellor,
    UnitKind::Marshal,
    UnitKind::HighAdmiral,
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
    w.issue_train(PlayerId(0), palace, UnitKind::HighAdmiral)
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
