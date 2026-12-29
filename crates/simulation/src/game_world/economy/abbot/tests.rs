//! The Abbot (#1972): its crew of monks, relic work, attaching to a General, the King's
//! orders, saves and determinism.
use super::*;
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

const P0: PlayerId = PlayerId(0);
fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn world() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(57)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w
}

fn advance(w: &mut GameWorld, seconds: u64) {
    for _ in 0..seconds * u64::from(w.config().tick_hz) {
        w.advance();
    }
}

fn monastery(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.insert_building(
        P0,
        BuildingKind::Monastery,
        TileRect::from_xywh(x, y, 3, 3),
        true,
    )
    .unwrap()
}

fn relic(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let id = w.allocate_entity_id().unwrap();
    w.put_ground_relic_for_test(at(x, y), id);
    id
}

fn monks(w: &mut GameWorld, count: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(P0, UnitKind::Monk, at(x + n % 4, y + n / 4))
                .unwrap()
        })
        .collect()
}

#[test]
fn the_crew_carries_a_relic_into_a_monastery_it_can_reach() {
    let mut w = world();
    w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    monks(&mut w, 3, 50, 52);
    relic(&mut w, 56, 51);
    let store = monastery(&mut w, 62, 50);
    advance(&mut w, 60);
    assert_eq!(w.monastery_relic_count(store), 1);
    assert_eq!(w.ground_relics().count(), 0);
}

#[test]
fn an_attached_abbot_follows_its_general_and_the_crew_follows_the_abbot() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(30, 30)).unwrap();
    let crew = monks(&mut w, 4, 31, 31);
    let general = w.spawn_kind(P0, UnitKind::General, at(32, 34)).unwrap();
    advance(&mut w, 3);
    w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(general))
        .unwrap();
    let card = w.abbot_status(abbot).unwrap();
    assert!(card.held_by_king);
    assert_eq!(card.goal, Some(AbbotGoal::General(general)));
    w.issue_move(general, at(80, 70)).unwrap();
    advance(&mut w, 120);
    let tile = |id| w.unit(id).unwrap().position.tile_floor();
    let near = |a: TileCoord, b: TileCoord| (a.x - b.x).abs().max((a.y - b.y).abs()) <= 12;
    assert!(
        near(tile(abbot), tile(general)),
        "{:?} {:?}",
        tile(abbot),
        tile(general)
    );
    assert!(crew.iter().all(|&m| near(tile(m), tile(general))));
    // The General falls: the order is done and the Abbot is its own master again.
    w.issue_delete(P0, &[general]).unwrap();
    advance(&mut w, 3);
    let card = w.abbot_status(abbot).unwrap();
    assert_eq!((card.goal, card.held_by_king), (None, false));
}

#[test]
fn a_saved_order_comes_back_held() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let general = w.spawn_kind(P0, UnitKind::General, at(52, 50)).unwrap();
    w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(general))
        .unwrap();
    advance(&mut w, 2);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let card = restored.abbot_status(abbot).unwrap();
    assert_eq!(card.goal, Some(AbbotGoal::General(general)));
    assert!(card.held_by_king);
}
