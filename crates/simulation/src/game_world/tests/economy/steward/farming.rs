use super::*;
use std::collections::BTreeSet;
mod gaps;
mod latch;
mod repair;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Empty land with wood already paid for, no TC producing extra residents,
/// and enough housing that every worker can concentrate on farming.
fn farmland(count: i32) -> (GameWorld, EntityId, Vec<EntityId>) {
    let mut w = world();
    w.set_fog_disabled(true);
    let footprint = aoe_core::TileRect::from_xywh(90, 90, 4, 4);
    let town_center = w
        .insert_building(PlayerId(0), BuildingKind::TownCenter, footprint, true)
        .unwrap();
    w.insert_building(
        PlayerId(0),
        BuildingKind::Mill,
        aoe_core::TileRect::from_xywh(105, 105, 2, 2),
        true,
    )
    .unwrap();
    for n in 0..10 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(10 + n * 3, 10, 2, 2),
            true,
        )
        .unwrap();
    }
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 50_000,
        gold: 10_000,
        stone: 10_000,
    };
    let steward = w
        .spawn_kind(PlayerId(0), UnitKind::Steward, at(89, 90))
        .unwrap();

    let workers = (0..count)
        .map(|n| {
            w.spawn_villager(PlayerId(0), at(115 + (n % 8) * 2, 115 + (n / 8) * 2))
                .unwrap()
        })
        .collect();
    w.issue_garrison(PlayerId(0), steward, town_center).unwrap();
    w.advance_garrisons(&mut Vec::new());
    assert!(w.unit(steward).is_none());
    (w, steward, workers)
}

fn farm(w: &mut GameWorld, x: i32, y: i32, complete: bool) -> EntityId {
    w.insert_building(
        PlayerId(0),
        BuildingKind::Farm,
        aoe_core::TileRect::from_xywh(x, y, 3, 3),
        complete,
    )
    .unwrap()
}

fn worker_farm(w: &GameWorld, worker: EntityId) -> Option<EntityId> {
    let tile = w.gather_tile(worker)?;
    w.player_buildings_of(PlayerId(0), BuildingKind::Farm)
        .find(|b| b.footprint.contains(tile))
        .map(|b| b.id)
}

fn farming_diagnostics(w: &GameWorld, workers: &[EntityId]) -> String {
    use crate::game_world::economy::WorkTarget;
    let unassigned: Vec<_> = workers
        .iter()
        .filter(|id| worker_farm(w, **id).is_none())
        .map(|id| {
            let u = w.unit(*id).unwrap();
            (
                *id,
                u.task,
                u.position,
                u.carried,
                w.economy
                    .steward_homes
                    .values()
                    .find_map(|h| h.stalls.get(id))
                    .copied(),
                w.gather_tile(*id),
                w.gathering_kind(*id),
                w.economy.builders.get(id).map(|job| {
                    (
                        job.building,
                        w.building(job.building).map(|b| {
                            (
                                b.footprint,
                                b.state,
                                b.work_done,
                                b.work_total,
                                b.food_remaining,
                            )
                        }),
                    )
                }),
            )
        })
        .collect();
    let mills: Vec<_> = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .filter(|b| b.is_complete())
        .map(|b| (b.id, b.footprint.min))
        .collect();
    let farms = w
        .player_buildings_of(PlayerId(0), BuildingKind::Farm)
        .count();
    let orphaned: Vec<_> = w
        .player_buildings_of(PlayerId(0), BuildingKind::Farm)
        .filter(|b| !workers.iter().any(|id| worker_farm(w, *id) == Some(b.id)))
        .map(|b| {
            let builders: Vec<_> = w
                .economy
                .builders
                .iter()
                .filter(|(_, job)| job.building == b.id)
                .map(|(id, _)| *id)
                .collect();
            (
                b.id,
                b.footprint,
                b.state,
                b.food_remaining,
                w.economy.gatherers.count_target(WorkTarget::Farm(b.id)),
                builders,
            )
        })
        .collect();
    format!(
        "unassigned (id,task,position,gather tile,kind,builder target): {unassigned:?}; farms: {farms}; completed Mills: {mills:?}; Farms without assigned farmer (id,footprint,state,food,reservations,builders): {orphaned:?}"
    )
}

#[test]
fn two_idle_farmers_reclaim_two_free_farms_in_one_pass_without_new_foundations() {
    let (mut w, steward, workers) = farmland(2);
    // Keep food first for both assignments, isolating live farm reservations
    // from the separate resource-search starvation covered by the large test.
    w.economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = 0;
    let a = farm(&mut w, 108, 105, true);
    let b = farm(&mut w, 108, 108, true);
    w.issue_farm(PlayerId(0), workers[0], a).unwrap();
    w.issue_farm(PlayerId(0), workers[1], b).unwrap();
    for worker in &workers {
        w.issue_stop(PlayerId(0), *worker).unwrap();
    }
    super::manager::pass(&mut w);
    let assigned: BTreeSet<_> = workers
        .iter()
        .filter_map(|id| worker_farm(&w, *id))
        .collect();
    assert_eq!(assigned, BTreeSet::from([a, b]));
    assert!(
        workers
            .iter()
            .all(|id| w.steward_controller(*id) == Some(steward))
    );
    assert_eq!(
        w.player_buildings_of(PlayerId(0), BuildingKind::Farm)
            .count(),
        2
    );
}

#[test]
fn managed_farmer_reseeds_the_same_plot_without_leaving_an_extra_farm() {
    let (mut w, steward, workers) = farmland(1);
    let plot = farm(&mut w, 108, 105, true);
    w.issue_farm(PlayerId(0), workers[0], plot).unwrap();
    advance(&mut w, 600);
    assert_eq!(w.steward_controller(workers[0]), Some(steward));
    let wood = w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    w.building_mut(plot).unwrap().food_remaining = Some(1);
    let mut rebuilding = false;
    for _ in 0..3_000 {
        w.advance();
        let building = w.building(plot).expect("prepaid plot survives reseeding");
        rebuilding |= !building.is_complete();
        if rebuilding && building.is_complete() && worker_farm(&w, workers[0]) == Some(plot) {
            assert!(building.food_remaining.unwrap() > 1);
            assert_eq!(w.steward_controller(workers[0]), Some(steward));
            assert_eq!(
                w.player_buildings_of(PlayerId(0), BuildingKind::Farm)
                    .count(),
                1
            );
            // Reseeding consumes a prepaid entry; replacement payment occurs
            // on the next bounded manager pass rather than at completion.
            super::manager::pass(&mut w);
            assert!(w.player_economy(PlayerId(0)).unwrap().stockpile.wood < wood);
            return;
        }
    }
    panic!("manager must refill reseed queue and keep its farmer on the same plot");
}

#[test]
fn an_adopted_farmer_gets_a_nearby_dropoff_without_abandoning_its_plot() {
    let (mut w, steward, workers) = farmland(1);
    let plot = farm(&mut w, 135, 105, true);
    w.issue_farm(PlayerId(0), workers[0], plot).unwrap();
    advance(&mut w, 2_000);
    assert_eq!(w.steward_controller(workers[0]), Some(steward));
    assert_eq!(worker_farm(&w, workers[0]), Some(plot));
    assert_eq!(
        w.player_buildings_of(PlayerId(0), BuildingKind::Farm)
            .count(),
        1,
        "keep the already paid-for plot"
    );
    let rect = w.building(plot).unwrap().footprint;
    let center = TileCoord::new(rect.min.x + 1, rect.min.y + 1);
    let dropoff = w
        .nearest_dropoff(PlayerId(0), center, ResourceKind::Food)
        .unwrap();
    let rect = w.building(dropoff).unwrap().footprint;
    let dx = center.x - center.x.clamp(rect.min.x - 1, rect.max.x);
    let dy = center.y - center.y.clamp(rect.min.y - 1, rect.max.y);
    assert!(
        dx * dx + dy * dy <= 36,
        "the adopted farmer must not keep hauling to a distant Mill"
    );
}

#[test]
fn feudal_town_saves_market_timber_while_the_age_food_is_already_in_store() {
    for hungry in [true, false] {
        let (mut w, _, _) = farmland(4);
        let seat = PlayerId(0);
        w.set_diplomacy_ai_seats(&[seat]);
        let p = w.economy.players.get_mut(&seat).unwrap();
        p.age = Age::Feudal;
        p.stockpile.wood = BuildingKind::Market.rules().cost.wood;
        if hungry {
            p.stockpile.food = 0;
        }
        for _ in 0..60 * w.config().tick_hz {
            w.advance();
        }
        assert_eq!(
            w.player_buildings_of(seat, BuildingKind::Farm)
                .next()
                .is_some(),
            hungry
        );
    }
}

/// Fields of five tiles reach further from a Mill of two: every plot a Steward
/// sows must still be a short walk from a depot, or it would pay for a Mill
/// beside each of them.
#[test]
fn every_field_a_steward_sows_is_within_the_delivery_distance() {
    let (mut w, _, workers) = farmland(16);
    advance(&mut w, 3_000);
    let player = PlayerId(0);
    let depots: Vec<_> = [BuildingKind::Mill, BuildingKind::TownCenter]
        .into_iter()
        .flat_map(|kind| w.player_buildings_of(player, kind).map(|b| b.footprint))
        .collect();
    let fields: Vec<_> = w
        .player_buildings_of(player, BuildingKind::Farm)
        .map(|b| b.footprint)
        .collect();
    assert!(fields.len() >= 12, "{}", farming_diagnostics(&w, &workers));
    for field in fields {
        assert_eq!([field.width(), field.height()], [5, 5]);
        let centre = TileCoord::new(field.min.x + 2, field.min.y + 2);
        assert!(
            depots
                .iter()
                .any(|depot| repair::ring_distance(*depot, centre) <= 36),
            "{field:?} is far from every depot {depots:?}"
        );
    }
}
