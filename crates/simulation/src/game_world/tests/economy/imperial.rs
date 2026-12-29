//! Imperial Age progression, unit lines and techs are pinned to the licensed
//! DE DAT (docs/economy/imperial.md); no source pixels live here.
use super::*;
use crate::{Age, Tech};

fn rich_castle() -> (GameWorld, EntityId) {
    let (mut w, _, tc) = village();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.researched = Tech::FeudalAge.bit() | Tech::CastleAge.bit();
    p.stockpile = crate::Stockpile {
        food: 20000,
        wood: 20000,
        gold: 20000,
        stone: 20000,
    };
    for i in 0..5 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(10 + 3 * (i % 10), 10 + 3 * (i / 10), 2, 2),
            true,
        )
        .unwrap();
    }
    (w, tc)
}

fn imperial(w: &mut GameWorld) {
    w.complete_research(PlayerId(0), Tech::ImperialAge, &mut Vec::new());
}

fn place(w: &mut GameWorld, kind: BuildingKind, slot: i32) -> EntityId {
    w.insert_building(
        PlayerId(0),
        kind,
        aoe_core::TileRect::from_xywh(
            120 + slot % 4 * 8,
            120 + slot / 4 * 8,
            kind.rules().side,
            kind.rules().depth,
        ),
        true,
    )
    .unwrap()
}

fn spawn(w: &mut GameWorld, kind: UnitKind) -> EntityId {
    w.spawn_kind(
        PlayerId(0),
        kind,
        WorldPosition::from_tile_center(TileCoord::new(90, 90)).unwrap(),
    )
    .unwrap()
}

#[test]
fn each_line_trains_its_newest_identity_and_upgrades_living_units() {
    let (mut w, _) = rich_castle();
    imperial(&mut w);
    for tech in [
        Tech::ManAtArms,
        Tech::LongSwordsman,
        Tech::TwoHandedSwordsman,
    ] {
        w.complete_research(PlayerId(0), tech, &mut Vec::new());
    }
    let barracks = place(&mut w, BuildingKind::Barracks, 0);
    w.issue_train(PlayerId(0), barracks, UnitKind::Militia)
        .unwrap();
    assert_eq!(
        w.building(barracks).unwrap().production_queue[0]
            .kind
            .unit(),
        Some(UnitKind::TwoHandedSwordsman)
    );
    let id = spawn(&mut w, UnitKind::TwoHandedSwordsman);
    let index = w.lookup[&id];
    w.units[index].state.hp -= 10;
    w.complete_research(PlayerId(0), Tech::Champion, &mut Vec::new());
    let u = w.unit(id).unwrap();
    assert_eq!((u.kind, u.hp, u.max_hp), (UnitKind::Champion, 60, 70));
    let stats = w.unit_stats(id).unwrap();
    assert_eq!(
        (stats.attack, stats.melee_armour, stats.pierce_armour),
        (14, 1, 1)
    );
    w.cancel_production_head_for_test(PlayerId(0), barracks)
        .unwrap();
    w.issue_train(PlayerId(0), barracks, UnitKind::Spearman)
        .unwrap();
    assert_eq!(
        w.building(barracks).unwrap().production_queue[0]
            .kind
            .unit(),
        Some(UnitKind::Spearman),
        "Pikeman is not yet researched"
    );
}
