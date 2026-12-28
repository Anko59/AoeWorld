use super::*;
use crate::TileVisibility;
use aoe_map::{CrossingKind, ProvinceCrossing, ProvinceNeighbor};

const POST: BuildingKind = BuildingKind::Outpost;

fn border(crossing: Option<TileCoord>) -> (GameWorld, EntityId) {
    let (mut w, town) = setup();
    let mut map = atlas([11, 12]);
    let province = &mut map.provinces[0];
    province.resources = [500, 0, 0, 0];
    province.neighbors.push(ProvinceNeighbor {
        id: 12,
        crossing: crossing.map(|from| ProvinceCrossing {
            from,
            to: TileCoord::new(128, from.y),
            kind: CrossingKind::Pass,
            walking_seconds: 1,
        }),
    });
    w.install_provinces(map);
    (w, town)
}

fn one_post(w: &mut GameWorld) {
    let cost = w.building_cost(P0, POST);
    let p = w.economy.players.get_mut(&P0).unwrap();
    p.stockpile.wood = cost.wood;
    p.stockpile.stone = cost.stone;
}

fn first_post(w: &mut GameWorld) -> (EntityId, TileCoord) {
    let hz = tick_hz(w);
    advance(w, 6 * hz);
    let b = w
        .player_buildings_of(P0, POST)
        .next()
        .expect("a dark approach");
    assert_eq!(w.player_buildings_of(P0, POST).count(), 1);
    assert!(!b.is_complete());
    assert!(w.economy.builders.assigned_count(b.id) > 0);
    (b.id, b.footprint.min)
}

#[test]
fn the_pass_gets_real_sight_and_a_replacement_after_its_lookout_is_lost() {
    let pass = TileCoord::new(127, 90);
    let (mut w, town) = border(Some(pass));
    assert_eq!(w.visibility(P0, pass), TileVisibility::Explored);
    let governor = governor_at(&mut w, town);
    one_post(&mut w);
    let (id, at) = first_post(&mut w);
    assert!(at.x < 128);
    assert_eq!((at.x - pass.x).abs() + (at.y - pass.y).abs(), 4);
    assert_eq!(w.governor_outposts_funded(), 1);
    assert_eq!(w.governor_centres_funded(), 0);
    let hz = tick_hz(&w);
    advance(&mut w, 180 * hz);
    assert!(w.building(id).unwrap().is_complete());
    assert_eq!(w.visibility(P0, pass), TileVisibility::Visible);
    assert_eq!(w.governor_card(governor).unwrap().stewards, 1);
    assert_eq!(
        w.player_buildings_of(P0, BuildingKind::TownCenter).count(),
        2
    );

    // Remove the lookout and any workers still providing their own sight.
    let mut lost = vec![id];
    lost.extend(
        w.units()
            .filter(|u| {
                let tile = u.position.tile_floor();
                (tile.x - pass.x).abs() <= 12 && (tile.y - pass.y).abs() <= 12
            })
            .map(|u| u.id),
    );
    w.issue_delete(P0, &lost).unwrap();
    let spare = WorldPosition::from_tile_center(TileCoord::new(84, 88)).unwrap();
    w.spawn_villager(P0, spare).unwrap();
    assert_eq!(w.visibility(P0, pass), TileVisibility::Explored);
    one_post(&mut w);
    let (replacement, at) = first_post(&mut w);
    assert_ne!(replacement, id);
    assert!(at.x < 128);
    assert_eq!((at.x - pass.x).abs() + (at.y - pass.y).abs(), 4);
    assert_eq!(w.governor_outposts_funded(), 2);
}

#[test]
fn a_dark_road_is_watched_without_tearing_up_the_road() {
    let (mut w, town) = border(None);
    let at = TileCoord::new(60, 170);
    let road = w
        .insert_building(
            P0,
            BuildingKind::Road,
            TileRect::from_xywh(at.x, at.y, 1, 1),
            true,
        )
        .unwrap();
    assert_eq!(
        w.visibility(P0, TileCoord::new(60, 166)),
        TileVisibility::Explored
    );
    governor_at(&mut w, town);
    let (_, site) = first_post(&mut w);
    assert_eq!((at.x - site.x).abs() + (at.y - site.y).abs(), 4);
    assert!(w.building(road).unwrap().is_complete());
}

#[test]
fn a_dark_border_gets_sight_before_the_interior_and_no_fog_needs_no_posts() {
    let (mut w, town) = border(None);
    w.set_fog_disabled(true);
    governor_at(&mut w, town);
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    assert_eq!(w.governor_outposts_funded(), 0);
    w.set_fog_disabled(false);
    let (_, at) = first_post(&mut w);
    assert!(
        at.x == 0 || at.x == 127 || at.y == 0 || at.y == 255,
        "{at:?}"
    );
}

#[test]
fn the_lookout_starts_on_known_ground_then_opens_land_for_a_second_town() {
    let (mut w, town) = super::settlement::large_province();
    w.set_tick_hz(5);
    let hz = tick_hz(&w);
    governor_at(&mut w, town);
    let mut lookout = None;
    for _ in 0..180 {
        advance(&mut w, 5 * hz);
        if lookout.is_none()
            && let Some(b) = w.player_buildings_of(P0, POST).next()
        {
            assert_ne!(
                w.visibility(P0, b.footprint.min),
                TileVisibility::Unexplored
            );
            lookout = Some(b.id);
        }
        if w.governor_centres_funded() > 0 {
            let post = lookout.expect("a new town needs more known land");
            assert!(w.building(post).unwrap().is_complete());
            return;
        }
    }
    panic!(
        "still one town after {} Outposts",
        w.governor_outposts_funded()
    );
}

#[test]
fn the_last_post_is_the_kings_until_a_direct_works_order_expires() {
    let (mut w, town) = border(None);
    let castle = w
        .insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(40, 120, 4, 4),
            true,
        )
        .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(40, 119)).unwrap();
    let vassal = w.spawn_kind(P0, UnitKind::Vassal, at).unwrap();
    w.issue_garrison(P0, vassal, castle).unwrap();
    advance(&mut w, 2);
    w.issue_vassal_settings(P0, vassal, crate::VassalSettings::new(0, 0, 0))
        .unwrap();
    governor_at(&mut w, town);
    one_post(&mut w);
    let hz = tick_hz(&w);
    let office = OfficeId::new(castle, OfficeRank::Castellan);
    let order = crate::Intent {
        at: TileCoord::new(50, 130),
        goal: Goal::WorksOrder(crate::WorksGoal::Build(POST)),
        priority: 10,
        deadline: Some(w.tick().0 + 10 * u64::from(hz)),
    };
    assert!(w.issue_works_order(P0, office, order));
    advance(&mut w, 8 * hz);
    assert_eq!(w.governor_outposts_funded(), 0);
    assert_eq!(
        w.player_economy(P0).unwrap().stockpile.wood,
        w.building_cost(P0, POST).wood
    );
    advance(&mut w, 8 * hz);
    assert_eq!(w.governor_outposts_funded(), 1);
}

#[test]
fn a_new_builder_finishes_the_same_paid_outpost() {
    let (mut w, town) = border(Some(TileCoord::new(127, 90)));
    governor_at(&mut w, town);
    one_post(&mut w);
    let (post, _) = first_post(&mut w);
    let builders: Vec<_> = w
        .economy
        .builders
        .iter()
        .filter_map(|(&id, task)| (task.building == post).then_some(id))
        .collect();
    w.issue_delete(P0, &builders).unwrap();
    let spare = WorldPosition::from_tile_center(TileCoord::new(84, 88)).unwrap();
    w.spawn_villager(P0, spare).unwrap();
    let hz = tick_hz(&w);
    advance(&mut w, 180 * hz);
    assert!(w.building(post).unwrap().is_complete());
    assert_eq!(w.governor_outposts_funded(), 1);
    assert_eq!(w.economy.foundations.provincial_sites(P0, POST).count(), 0);
}

#[test]
fn one_visit_can_send_a_builder_without_inspecting_a_thousand_villagers() {
    let (mut w, town) = border(Some(TileCoord::new(127, 90)));
    governor_at(&mut w, town);
    for x in 150..190 {
        for y in 140..165 {
            let at = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
            w.spawn_villager(P0, at).unwrap();
        }
    }
    let before = w.economy.offices.governor_work();
    let now = w.tick().0;
    w.economy
        .offices
        .wake_governor(OfficeId::governor(P0, 11), now);
    w.advance_governors();
    let work = w.economy.offices.governor_work() - before;
    assert_eq!(w.governor_outposts_funded(), 1);
    assert!(work < 1000, "{work} items examined on one visit");
}
