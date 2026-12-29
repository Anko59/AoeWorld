//! Office mode for idle villagers (issue 1524 W2 item 4): in a domain no
//! person watches, idle villagers take the domain's known offers in bulk
//! after one full search, without a map search each.

mod building;
mod expedition;
mod woods;

use super::*;
use crate::HumanView;

/// Twenty villagers of a Steward's wood realm (`kingdom::wood_realm`); a person at seat 1 looks at the town when `watched`,
/// else far away. Resource searches over six visits, and the villagers then
/// cutting wood.
fn woodcutters(watched: bool) -> (usize, usize) {
    let (mut w, _, ids, node) = super::kingdom::wood_realm(20);
    w.set_human_seats(&[PlayerId(1)]);
    let region = if watched {
        aoe_core::TileRect::from_xywh(node.tile.x - 30, node.tile.y - 20, 80, 60)
    } else {
        aoe_core::TileRect::from_xywh(2_000, 2_000, 64, 36)
    };
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region,
        unit_zoom: true,
    }]);
    let mut searches = 0;
    for _ in 0..6 * STEWARD_RULES_PERIOD {
        w.advance();
        searches += w.steward_work().resource_searches;
    }
    let cutting = ids
        .iter()
        .filter(|&&id| w.gathering_kind(id) == Some(ResourceKind::Wood))
        .count();

    (searches, cutting)
}

const STEWARD_RULES_PERIOD: u32 = crate::STEWARD_RULES.period_ticks as u32;

#[test]
fn an_unwatched_domain_employs_its_idle_villagers_without_a_search_each() {
    let (watched_searches, watched) = woodcutters(true);
    let (searches, cutting) = woodcutters(false);
    assert!(watched >= 10, "watched: {watched} cutting wood");
    assert!(
        cutting * 5 >= watched * 4,
        "unwatched {cutting} cutting wood against watched {watched}"
    );
    assert!(
        searches * 2 <= watched_searches,
        "searches: unwatched {searches} against watched {watched_searches}"
    );
}

#[test]
fn arrival_reopens_an_unwatched_town_before_its_next_audit() {
    let (mut w, steward, _, node) = super::kingdom::wood_realm(4);
    let tc = w.steward_town_center(steward).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(2000, 2000, 64, 36),
        unit_zoom: true,
    }]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(tc));
    for _ in 0..4 * STEWARD_RULES_PERIOD {
        w.advance();
        if w.route_metrics.town_recesses > 0 {
            break;
        }
    }
    let audit = w.economy.steward_homes[&steward].visit_by;
    assert!(audit > w.tick.0 + 2 * u64::from(STEWARD_RULES_PERIOD));
    let before = w.route_metrics.town_recalls;
    let worker = super::kingdom::workers_near(&mut w, node.tile, 1)[0];
    for _ in 0..2 * STEWARD_RULES_PERIOD {
        w.advance();
        if w.gathering_kind(worker).is_some() {
            break;
        }
    }
    assert!(w.route_metrics.town_recalls > before);
    assert_eq!(w.gathering_kind(worker), Some(ResourceKind::Wood));
    assert!(w.tick.0 < audit);
}

#[test]
fn a_new_farm_ends_a_neighbourhood_wait_even_if_the_last_search_failed() {
    let (mut w, tc) = setup();
    let steward = trained(&mut w, tc);
    w.set_human_seats(&[PlayerId(1)]);
    // Only the waiting crew can take the new plot. Remove the separate
    // starting crew near the other Town Center before issuing any jobs.
    let starters: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    for id in starters {
        w.kill_unit(w.lookup[&id]);
        w.remove_unit(id);
    }
    let mut ids = Vec::new();
    for y in 96..100 {
        for x in 96..100 {
            ids.push(
                w.spawn_kind(
                    PlayerId(0),
                    UnitKind::Villager,
                    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
                )
                .unwrap(),
            );
        }
    }
    w.issue_garrison(PlayerId(0), steward, tc).unwrap();
    w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile = Stockpile::default();
    advance(&mut w, STEWARD_RULES_PERIOD * 6);
    assert!(w.route_metrics.shared_retries > 0);
    let farm = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(104, 96, 3, 3),
            true,
        )
        .unwrap();
    advance(&mut w, STEWARD_RULES_PERIOD * 16);
    let job = crate::game_world::economy::WorkTarget::Farm(farm);
    assert_eq!(w.economy.gatherers.count_target(job), 1);
    assert_eq!(
        ids.iter()
            .filter(|&&id| w.economy.gatherers.occupied(job, id) == 0)
            .count(),
        1
    );
}
