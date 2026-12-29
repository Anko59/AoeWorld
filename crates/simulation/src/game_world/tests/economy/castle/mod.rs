//! Castle progression is pinned to the licensed DAT; no source pixels live here.
use super::*;
use crate::{Age, Tech};
mod palace;

fn rich_feudal() -> (GameWorld, EntityId) {
    let (mut w, _, tc) = village();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Feudal;
    p.researched = Tech::FeudalAge.bit();
    p.stockpile = crate::Stockpile {
        food: 10000,
        wood: 10000,
        gold: 10000,
        stone: 10000,
    };
    p.population_cap = 200;
    (w, tc)
}

#[test]
fn crossbow_upgrade_rewrites_queues_preserves_progress_and_changes_future_training() {
    let (mut w, _) = rich_feudal();
    let range = w
        .insert_building(
            PlayerId(0),
            BuildingKind::ArcheryRange,
            aoe_core::TileRect::from_xywh(90, 90, 3, 3),
            true,
        )
        .unwrap();
    w.insert_building(
        PlayerId(0),
        BuildingKind::House,
        aoe_core::TileRect::from_xywh(96, 90, 2, 2),
        true,
    )
    .unwrap();
    w.issue_train(PlayerId(0), range, UnitKind::Archer).unwrap();
    let before = w.building(range).unwrap().production_queue[0].total_ticks / 2;
    w.building_mut(range).unwrap().production_queue[0].progress_ticks = before;
    w.complete_research(PlayerId(0), Tech::CastleAge, &mut Vec::new());
    w.complete_research(PlayerId(0), Tech::Crossbowman, &mut Vec::new());
    let entry = &w.building(range).unwrap().production_queue[0];
    assert_eq!(entry.kind.unit(), Some(UnitKind::Crossbowman));
    assert_eq!(entry.total_ticks, 27 * u64::from(w.config().tick_hz));
    assert_eq!(entry.progress_ticks, entry.total_ticks / 2);
    w.issue_train(PlayerId(0), range, UnitKind::Archer).unwrap();
    assert_eq!(
        w.building(range).unwrap().production_queue[1].kind.unit(),
        Some(UnitKind::Crossbowman)
    );
}
