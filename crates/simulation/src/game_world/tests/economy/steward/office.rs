//! Office mode (#1370 B2b): a Steward's transfer no person sees is timed,
//! not walked; the villager is set down beside the destination and works
//! there. A view over either end sends it walking.
use super::manager::{active, pass};
use super::*;
use crate::{HumanView, StewardSettings};

/// Six villagers adopted by a Steward whose cap then drops to two, and a
/// second Steward with room 110 tiles east. A person at seat 1 looks at
/// `look` (the land between and both towns, or far away).
fn scene(look: aoe_core::TileRect) -> (GameWorld, EntityId, Vec<EntityId>) {
    let (mut w, _, first) = active();
    let settings = |cap| StewardSettings {
        cap,
        training: false,
        ..StewardSettings::default()
    };
    w.issue_steward_settings(PlayerId(0), first, settings(60))
        .unwrap();
    let second_tc = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(210, 90, 4, 4),
            true,
        )
        .unwrap();
    let second = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Steward,
            WorldPosition::from_tile_center(TileCoord::new(209, 91)).unwrap(),
        )
        .unwrap();
    w.issue_garrison(PlayerId(0), second, second_tc).unwrap();
    advance(&mut w, 200);
    w.issue_steward_settings(PlayerId(0), second, settings(60))
        .unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: look,
        unit_zoom: true,
    }]);
    let ids: Vec<_> = (0..6)
        .map(|n| {
            w.spawn_villager(
                PlayerId(0),
                WorldPosition::from_tile_center(TileCoord::new(96 + n, 96)).unwrap(),
            )
            .unwrap()
        })
        .collect();
    pass(&mut w);
    w.issue_steward_settings(PlayerId(0), first, settings(2))
        .unwrap();
    (w, second, ids)
}

/// Ticks played, the most villagers seen between the towns at once, and
/// those the second Steward took.
fn transfer(look: aoe_core::TileRect) -> (usize, usize) {
    let (mut w, second, ids) = scene(look);
    let mut between = 0;
    for _ in 0..4_000 {
        w.advance();
        let now = ids
            .iter()
            .filter(|&&id| (120..190).contains(&w.unit(id).unwrap().position.tile_floor().x))
            .count();
        between = between.max(now);
    }
    let taken = ids
        .iter()
        .filter(|&&id| w.steward_controller(id) == Some(second))
        .count();
    let now = w.tick().0;
    assert!(
        w.economy
            .stewards
            .office_transfers
            .values()
            .all(|&(due, _)| due > now),
        "a held transfer outlived its walk at tick {now}: {:?}",
        w.economy.stewards.office_transfers
    );
    (between, taken)
}

#[test]
fn a_transfer_nobody_sees_is_timed_and_set_down_at_the_destination() {
    let far = aoe_core::TileRect::from_xywh(2_000, 2_000, 64, 36);
    let (between, taken) = transfer(far);
    assert_eq!(between, 0, "a held villager crossed the land");
    assert!(
        taken >= 3,
        "{taken} villagers set down and taken by the second Steward"
    );
    let both = aoe_core::TileRect::from_xywh(80, 70, 150, 50);
    let (between, taken) = transfer(both);
    assert!(between > 0, "a watched transfer is walked");
    assert!(taken >= 3, "{taken} villagers walked to the second Steward");
}

/// #1884: buildings raised over a held transfer's landing during the timed
/// trip leave no spot to set the villager down and no tile to walk to. It
/// must stand idle (or keep carrying), not stay `Moving` with no order.
#[test]
fn a_transfer_whose_landing_is_built_over_is_released_not_left_moving() {
    let far = aoe_core::TileRect::from_xywh(2_000, 2_000, 64, 36);
    let (mut w, _, ids) = scene(far);
    let mut held = Vec::new();
    for _ in 0..2_000 {
        w.advance();
        held = w
            .economy
            .stewards
            .office_transfers
            .clone()
            .into_iter()
            .collect();
        if !held.is_empty() {
            break;
        }
    }
    assert!(!held.is_empty(), "no transfer was held");
    for (_, (_, to)) in &held {
        let at = to.tile_floor();
        for dy in (-6..=6).step_by(2) {
            for dx in (-6..=6).step_by(2) {
                let rect = aoe_core::TileRect::from_xywh(at.x + dx, at.y + dy, 2, 2);
                let _ = w.insert_building(PlayerId(1), BuildingKind::House, rect, true);
            }
        }
    }
    for _ in 0..4_000 {
        w.advance();
    }
    let stuck: Vec<_> = ids
        .iter()
        .filter(|&&id| {
            let index = w.lookup[&id];
            let unit = &w.units[index];
            unit.state.hp > 0 && unit.order.is_none() && unit.state.task == crate::UnitTask::Moving
        })
        .collect();
    assert!(
        stuck.is_empty(),
        "villagers left Moving with no order: {stuck:?}"
    );
}

#[test]
fn an_empty_town_advertises_its_real_free_plot_before_accepting_migrants() {
    let far = aoe_core::TileRect::from_xywh(2000, 2000, 64, 36);
    let (mut w, second, ids) = scene(far);
    let first = w
        .economy
        .steward_homes
        .keys()
        .copied()
        .find(|&id| id != second && w.steward_town_center(id).is_some())
        .unwrap();
    let worker = ids[0];
    assert!(w.steward_vacancies(first, worker).is_none());
    w.set_diplomacy_ai_seats(&[PlayerId(0)]);
    assert!(
        !w.steward_vacancies(first, worker)
            .unwrap()
            .contains_key(&second)
    );
    let farm = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(204, 93, 3, 3),
            true,
        )
        .unwrap();
    let offers = w.steward_vacancies(first, worker).unwrap();
    assert_eq!(offers.get(&second), Some(&1));
    let at = w.unit(worker).unwrap().position;
    let mut incoming = std::collections::BTreeMap::new();
    assert_eq!(
        w.steward_with_room(PlayerId(0), first, at, &incoming, Some(&offers))
            .unwrap()
            .0,
        second
    );
    incoming.insert(second, 1);
    assert!(
        w.steward_with_room(PlayerId(0), first, at, &incoming, Some(&offers))
            .is_none()
    );
    assert_eq!(
        w.steward_with_room(PlayerId(0), first, at, &incoming, None)
            .unwrap()
            .0,
        second
    );
    w.remove_building(farm);
    assert!(
        !w.steward_vacancies(first, worker)
            .unwrap()
            .contains_key(&second)
    );
    w.set_human_seats(&[PlayerId(0)]);
    assert!(w.steward_vacancies(first, worker).is_none());
}

#[test]
fn a_rejected_walk_after_a_blocked_office_arrival_releases_the_worker() {
    let far = aoe_core::TileRect::from_xywh(2000, 2000, 64, 36);
    let (mut w, second, ids) = scene(far);
    for _ in 0..400 {
        if ids
            .iter()
            .any(|id| w.economy.stewards.office_transfers.contains_key(id))
        {
            break;
        }
        w.advance();
    }
    let worker = ids
        .into_iter()
        .find(|id| w.economy.stewards.office_transfers.contains_key(id))
        .unwrap();
    assert!(
        w.economy
            .stewards
            .transfers
            .to(second)
            .any(|id| id == worker)
    );
    let before = w.unit(worker).unwrap().position;
    // The booked set-down point is now inside a building. A new view
    // forces the transfer to try an ordinary walk to this blocked tile.
    let blocked = WorldPosition::from_tile_center(TileCoord::new(211, 91)).unwrap();
    assert!(!w.route_tile_admitted(PlayerId(0), blocked.tile_floor()));
    w.economy
        .stewards
        .office_transfers
        .insert(worker, (w.tick.0 + 1, blocked));
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(190, 72, 48, 48),
        unit_zoom: true,
    }]);
    w.advance();
    let unit = w.unit(worker).unwrap();
    assert_eq!(unit.position, before);
    assert!(!unit.moving && !unit.planning && w.units[w.lookup[&worker]].order.is_none());
    assert_eq!(unit.task, crate::UnitTask::Idle);
    assert!(!w.economy.stewards.office_transfers.contains_key(&worker));
    assert!(!w.economy.stewards.transfers.contains_key(&worker));
    assert!(!w.excluded_from_hiring(worker));
}
