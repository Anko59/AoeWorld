//! Office mode, B2b (#1370): the walks of gatherers no person watches. Sent
//! to a forest, they stay parked beside their Town Center and bank its wood;
//! a view arriving over them sends them walking to it at once, from where
//! they stand: nothing jumps.
use super::office_mode::{FAR, TOWN, VILLAGERS, camp_world, look};
use super::*;

fn positions(w: &GameWorld, ids: &[EntityId]) -> Vec<WorldPosition> {
    ids.iter().map(|&id| w.unit(id).unwrap().position).collect()
}

#[test]
fn an_unwatched_villager_sent_to_work_stays_parked_and_asks_for_no_route() {
    let (mut w, ids) = camp_world(16, false);
    let parked = positions(&w, &ids);
    let routes = w.route_scheduler_stats().metrics.orders;
    advance(&mut w, 3_000);
    assert_eq!(positions(&w, &ids), parked);
    assert_eq!(w.route_scheduler_stats().metrics.orders, routes);
    assert!(w.player_economy(PlayerId(0)).unwrap().stockpile.wood > 0);
    for &id in &ids {
        assert_eq!(w.unit(id).unwrap().task, UnitTask::Gathering);
    }
}

#[test]
fn a_view_arriving_sends_parked_villagers_walking_at_once_without_a_jump() {
    let (mut w, ids) = camp_world(16, false);
    advance(&mut w, 1_000);
    look(&mut w, TOWN);
    let mut last = positions(&w, &ids);
    let mut walking = 0;
    for tick in 0..200 {
        w.advance();
        let now = positions(&w, &ids);
        for (before, after) in last.iter().zip(&now) {
            let step = (before.x - after.x).abs().max((before.y - after.y).abs());
            assert!(
                step <= aoe_core::FIXED_SUBUNITS_PER_TILE,
                "tick {tick}: a villager moved {step} subunits in one tick"
            );
        }
        if tick == 10 {
            walking = ids.iter().filter(|&&id| w.unit(id).unwrap().moving).count();
        }
        last = now;
    }
    assert!(
        walking * 4 >= ids.len() * 3,
        "{walking} of {} villagers walking 10 ticks after the view arrived",
        ids.len()
    );
    // Watched, they reach the forest and work it unit by unit.
    let mut reached = vec![false; ids.len()];
    for _ in 0..1_000 {
        w.advance();
        for (seen, &id) in reached.iter_mut().zip(&ids) {
            *seen |= w.unit(id).unwrap().position.tile_floor().x >= TOWN.x + 4 + 16 - 2;
        }
    }
    let at_work = reached.iter().filter(|&&r| r).count();
    assert!(
        at_work * 4 >= VILLAGERS as usize * 3,
        "{at_work} reached the forest"
    );
}

#[test]
fn a_view_leaving_parks_villagers_where_they_stand() {
    let (mut w, ids) = camp_world(8, true);
    advance(&mut w, 600);
    look(&mut w, FAR);
    // The region just left stays watched for a while (`LEFT_VIEW_TICKS`).
    advance(&mut w, 1_200);
    let parked = positions(&w, &ids);
    advance(&mut w, 1_200);
    let still = positions(&w, &ids)
        .iter()
        .zip(&parked)
        .filter(|(a, b)| a == b)
        .count();
    assert!(
        still * 4 >= ids.len() * 3,
        "{still} of {} parked",
        ids.len()
    );
}

/// A view over the forest alone, not over the parked villagers beside their
/// Town Center 40 tiles away, still sends them to work: the forest shows its
/// workers arriving.
#[test]
fn a_view_over_the_work_site_alone_sends_its_parked_villagers_walking() {
    let (mut w, ids) = camp_world(40, false);
    advance(&mut w, 1_000);
    let parked = positions(&w, &ids);
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(TOWN.x + 40, TOWN.y - 20, 40, 40),
        unit_zoom: true,
    }]);
    advance(&mut w, 20);
    let walked = positions(&w, &ids)
        .iter()
        .zip(&parked)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        walked * 4 >= ids.len() * 3,
        "{walked} of {} left their parking spot",
        ids.len()
    );
}
