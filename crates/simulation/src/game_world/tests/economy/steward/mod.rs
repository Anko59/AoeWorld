mod adoption;
mod bulk;
mod census;
mod farming;
mod governor;
mod kingdom;
mod manager;
mod movement;
mod office;
mod realm;
mod resources;
mod settings;
mod territory;
use super::*;
use crate::{Age, Stockpile};

fn setup() -> (GameWorld, EntityId) {
    setup_in(village().0)
}

fn setup_in(mut w: GameWorld) -> (GameWorld, EntityId) {
    // A domain grows only over ground its owner has explored.
    fixture::survey(&mut w, PlayerId(0), TileCoord::new(100, 100), 150);
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(90, 90, 4, 4),
            true,
        )
        .unwrap();
    for x in [15, 18, 21] {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(x, 150, 2, 2),
            true,
        )
        .unwrap();
    }
    (w, town_center)
}

fn trained(w: &mut GameWorld, town_center: EntityId) -> EntityId {
    w.issue_train(PlayerId(0), town_center, UnitKind::Steward)
        .unwrap();
    let ticks = 60 * w.config().tick_hz;
    advance(w, ticks);
    w.units().find(|u| u.kind == UnitKind::Steward).unwrap().id
}

#[test]
fn steward_cost_and_one_per_town_center_include_queue_and_garrison() {
    let (mut w, town_center) = setup();
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    w.issue_train(PlayerId(0), town_center, UnitKind::Steward)
        .unwrap();
    let after = w.player_economy(PlayerId(0)).unwrap().stockpile;
    assert_eq!(
        (before.food - after.food, before.gold - after.gold),
        (1_000, 1_000)
    );
    let hash = w.canonical_hash();
    assert_eq!(
        w.issue_train(PlayerId(0), town_center, UnitKind::Steward),
        Err(EconomyError::StewardExists)
    );
    assert_eq!(
        w.canonical_hash(),
        hash,
        "refusal must not charge or mutate"
    );
    w.cancel_production_head_for_test(PlayerId(0), town_center)
        .unwrap();
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile, before);
    let id = trained(&mut w, town_center);
    assert_eq!(w.steward_town_center(id), None);
    w.issue_train(PlayerId(0), town_center, UnitKind::Steward)
        .unwrap();
    w.cancel_production_head_for_test(PlayerId(0), town_center)
        .unwrap();
    w.issue_garrison(PlayerId(0), id, town_center).unwrap();
    advance(&mut w, 2);
    assert!(w.unit(id).is_none());
    assert_eq!(w.building(town_center).unwrap().garrison[0].unit.id, id);
    assert_eq!(
        w.issue_train(PlayerId(0), town_center, UnitKind::Steward),
        Err(EconomyError::StewardExists)
    );
}

#[test]
fn roaming_steward_can_move_and_queue_orders_beyond_the_old_domain() {
    let (mut w, town_center) = setup();
    let id = trained(&mut w, town_center);
    let far = WorldPosition::from_tile_center(TileCoord::new(210, 92)).unwrap();
    assert_eq!(w.issue_move(id, far), Ok(true));
    w.issue_queued_move(
        id,
        WorldPosition::from_tile_center(TileCoord::new(220, 92)).unwrap(),
    )
    .unwrap();
    advance(&mut w, 4_000);
    assert_eq!(
        w.unit(id).unwrap().position.tile_floor(),
        TileCoord::new(220, 92)
    );
    assert_eq!(w.steward_town_center(id), None);
    assert_eq!(w.steward_work().domains, 0);
}

#[test]
fn destruction_does_not_restrict_a_roaming_steward_or_soft_separation() {
    let (mut w, town_center) = setup();
    let start = WorldPosition::from_tile_center(TileCoord::new(195, 92)).unwrap();
    // The lower-numbered body holds its ground and the higher one gives way,
    // so the steward is the later of the two.
    w.spawn_villager(PlayerId(0), start).unwrap();
    let id = w.spawn_kind(PlayerId(0), UnitKind::Steward, start).unwrap();
    advance(&mut w, 100);
    assert_ne!(
        w.unit(id).unwrap().position,
        start,
        "normal soft separation applies"
    );
    w.destroy_building(town_center);
    let far = WorldPosition::from_tile_center(TileCoord::new(210, 92)).unwrap();
    w.issue_move(id, far).unwrap();
    advance(&mut w, 1_000);
    assert_eq!(w.unit(id).unwrap().position.tile_floor(), far.tile_floor());
    assert_eq!(w.steward_town_center(id), None);
}
