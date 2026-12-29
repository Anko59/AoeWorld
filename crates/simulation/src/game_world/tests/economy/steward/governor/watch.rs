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
    let [_, wood, _, stone] = p.manager_reserve();
    p.stockpile.wood = wood + cost.wood;
    p.stockpile.stone = stone + cost.stone;
    assert_eq!(p.manager_stock().wood, cost.wood);
    assert_eq!(p.manager_stock().stone, cost.stone);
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
fn reserve_reports_a_governor_waiting_to_pay_for_a_lookout() {
    let (mut w, town) = border(Some(TileCoord::new(127, 90)));
    governor_at(&mut w, town);
    one_post(&mut w);
    w.issue_manager_reserve(P0, Some(100)).unwrap();
    let hz = tick_hz(&w);
    advance(&mut w, 6 * hz);
    assert_eq!(w.governor_outposts_funded(), 0);
    let player = w.player_economy(P0).unwrap();
    assert!(player.reserve_wait(w.tick.0)[1]);
    assert!(player.reserve_refusals() > 0);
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
