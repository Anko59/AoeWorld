use super::*;

mod saved_trips;

#[test]
fn a_starting_villager_promptly_resumes_a_house_behind_the_town_center() {
    for pause in [0, 8, 17, 26, 35, 44, 53, 62, 71] {
        resumes_house_after(pause);
    }
}

fn resumes_house_after(pause: u32) {
    let (mut world, _, center) = village();
    let footprint = world.building(center).unwrap().footprint;
    let builder = world
        .units()
        .find(|u| u.kind == UnitKind::Villager)
        .unwrap()
        .id;
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(footprint.min.x + 1, footprint.max.y),
            false,
        )
        .unwrap();
    advance(&mut world, pause);
    world.issue_stop(PlayerId(0), builder).unwrap();
    world
        .issue_construct(PlayerId(0), &[builder], house)
        .unwrap();
    // Allow the annex/sheep detour, with a second left for the browser HUD.
    for _ in 0..180 {
        world.advance();
        if world.unit(builder).unwrap().task == UnitTask::Building {
            return;
        }
    }
    panic!(
        "builder still approaching after nine seconds (paused at tick {pause}): {:?}",
        world.unit(builder)
    );
}

fn ring_around_house(world: &mut GameWorld, origin: TileCoord) -> Vec<EntityId> {
    let mut walls = Vec::new();
    for y in -2..=3 {
        for x in -2..=3 {
            if x == -2 || y == -2 || x == 3 || y == 3 {
                walls.push(
                    world
                        .insert_building(
                            PlayerId(0),
                            BuildingKind::PalisadeWall,
                            TileRect::from_xywh(origin.x + x, origin.y + y, 1, 1),
                            true,
                        )
                        .unwrap(),
                );
            }
        }
    }
    walls
}

/// A site only another villager can reach is refused before it is placed
/// when the order names its builders: only they are sent, so placing it
/// would charge, refund and remove it in the same call (#978: 92% of the
/// foundations placed on the owner's Asia game).
#[test]
fn a_site_its_named_builders_cannot_reach_is_refused_before_it_is_placed() {
    let (mut world, _, _) = village();
    let player = PlayerId(0);
    let origin = at(100, 100);
    fixture::survey(&mut world, player, origin, 8);
    let outside = villager_at(&mut world, 95, 100);
    ring_around_house(&mut world, origin);
    // The player's own villager inside the ring reaches the site.
    villager_at(&mut world, 99, 100);
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_build(player, &[outside], BuildingKind::House, origin, false),
        Err(EconomyError::Movement(crate::GameWorldError::Unreachable)),
    );
    assert_eq!(
        world.canonical_hash(),
        before,
        "nothing placed, charged or refunded"
    );
    assert!(
        world
            .issue_build(player, &[], BuildingKind::House, origin, false)
            .is_ok(),
        "with no builder named the site is queued for the villager inside"
    );
}

fn commuting_builder() -> (GameWorld, EntityId, EntityId) {
    let (mut w, _, _) = village();
    w.set_human_seats(&[PlayerId(1)]);
    let id = villager_at(&mut w, 90, 100);
    fixture::survey(&mut w, PlayerId(0), at(100, 100), 6);
    let site = w
        .issue_build(PlayerId(0), &[id], BuildingKind::House, at(100, 100), false)
        .unwrap();
    (w, id, site)
}

#[test]
fn watching_a_commute_restores_the_route_before_arrival() {
    let (mut w, id, _) = commuting_builder();
    let (due, end) = w.economy.commuting[&id];
    w.advance();
    w.advance();
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        unit_zoom: true,
        region: aoe_core::TileRect::from_xywh(95, 98, 8, 8),
    }]);
    w.advance();
    assert!(w.tick.0 < due);
    assert!(!w.economy.commuting.contains_key(&id));
    assert_ne!(w.unit(id).unwrap().position, end);
    assert_eq!(w.route_metrics.commute_fallbacks, 1);
    assert!(w.movement_order(id).is_some());
}

/// Others finished the site during its trip: the villager arrives without a
/// job, so it must not keep the look of one that is still on its way.
#[test]
fn a_commuter_whose_site_is_finished_on_the_way_arrives_idle() {
    let (mut w, _, _) = village();
    w.set_human_seats(&[PlayerId(1)]);
    let far = villager_at(&mut w, 80, 100);
    let near = villager_beside(&mut w, 100, 100);
    fixture::survey(&mut w, PlayerId(0), at(100, 100), 6);
    let crew = [near, far];
    let site = w
        .issue_build(PlayerId(0), &crew, BuildingKind::House, at(100, 100), false)
        .unwrap();
    let (due, end) = w.economy.commuting[&far];
    let house = w.economy.buildings.get_mut(&site).unwrap();
    house.work_done = house.work_total - 6;
    while w.tick.0 + 1 < due {
        w.advance();
    }
    assert!(w.building(site).unwrap().is_complete());
    assert!(!w.economy.builders.contains_key(&far));
    w.advance();
    assert_eq!(w.route_metrics.commute_arrivals, 1);
    let villager = w.unit(far).unwrap();
    assert_eq!(villager.position, end);
    assert_eq!(villager.task, UnitTask::Idle);
}
