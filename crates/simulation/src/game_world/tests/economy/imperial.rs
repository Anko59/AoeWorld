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
fn imperial_age_needs_castle_age_and_two_distinct_castle_age_buildings() {
    let (mut w, tc) = rich_castle();
    assert_eq!(
        w.issue_research(PlayerId(0), tc, Tech::ImperialAge),
        Err(EconomyError::TechRequirementMissing)
    );
    // Duplicates and Towers do not count; neither does a second University.
    place(&mut w, BuildingKind::University, 0);
    place(&mut w, BuildingKind::University, 1);
    place(&mut w, BuildingKind::WatchTower, 2);
    assert_eq!(
        w.issue_research(PlayerId(0), tc, Tech::ImperialAge),
        Err(EconomyError::TechRequirementMissing)
    );
    place(&mut w, BuildingKind::SiegeWorkshop, 3);
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    w.issue_research(PlayerId(0), tc, Tech::ImperialAge)
        .unwrap();
    let after = w.player_economy(PlayerId(0)).unwrap().stockpile;
    assert_eq!(
        (before.food - after.food, before.gold - after.gold),
        (1000, 800)
    );
    let ticks = 190 * w.config().tick_hz;
    advance(&mut w, ticks - 1);
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().age, Age::Castle);
    advance(&mut w, 1);
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().age, Age::Imperial);
    assert!(w.is_feudal(PlayerId(0)), "earlier unlocks remain available");
    assert!(w.has_researched(PlayerId(0), Tech::ImperialAge));
}

#[test]
fn imperial_age_is_refused_before_castle_age_and_cancelling_refunds_it() {
    let (mut w, _, tc) = village();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Feudal;
    p.researched = Tech::FeudalAge.bit();
    p.stockpile = crate::Stockpile {
        food: 5000,
        wood: 5000,
        gold: 5000,
        stone: 5000,
    };
    assert_eq!(
        w.issue_research(PlayerId(0), tc, Tech::ImperialAge),
        Err(EconomyError::RequiresCastleAge)
    );
    let (mut w, tc) = rich_castle();
    place(&mut w, BuildingKind::University, 0);
    place(&mut w, BuildingKind::Monastery, 1);
    let before = w.player_economy(PlayerId(0)).unwrap().stockpile;
    w.issue_research(PlayerId(0), tc, Tech::ImperialAge)
        .unwrap();
    w.cancel_production_head_for_test(PlayerId(0), tc).unwrap();
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile, before);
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

#[test]
fn imperial_units_cannot_be_trained_before_their_age_or_technology() {
    let (mut w, _) = rich_castle();
    let stable = place(&mut w, BuildingKind::Stable, 0);
    assert_eq!(
        w.issue_train(PlayerId(0), stable, UnitKind::Paladin),
        Err(EconomyError::RequiresImperialAge)
    );
    imperial(&mut w);
    assert_eq!(
        w.issue_train(PlayerId(0), stable, UnitKind::Paladin),
        Err(EconomyError::TechRequirementMissing)
    );
    w.complete_research(PlayerId(0), Tech::Cavalier, &mut Vec::new());
    w.issue_train(PlayerId(0), stable, UnitKind::Knight)
        .unwrap();
    assert_eq!(
        w.building(stable).unwrap().production_queue[0].kind.unit(),
        Some(UnitKind::Cavalier)
    );
}

#[test]
fn imperial_age_keeps_castle_age_building_strength_and_is_deterministic() {
    let run = || {
        let (mut w, tc) = rich_castle();
        let castle_hp = w.building(tc).unwrap().max_hp;
        imperial(&mut w);
        assert_eq!(w.building(tc).unwrap().max_hp, castle_hp);
        assert_eq!(w.building(tc).unwrap().age, Age::Imperial);
        advance(&mut w, 40);
        w.canonical_hash()
    };
    assert_eq!(run(), run());
}
