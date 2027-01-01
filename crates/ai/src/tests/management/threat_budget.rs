//! The management, fortification and navy cases of
//! `ai/tests/scaling/test_threat_budget.py`: a peaceful settlement spends its
//! workforce and savings on growth, a threatened one on its defence.

use aoe_sdk::{BuildingKind, EntityId, Event, PlayerId, TileCoord, UnitKind};

use super::fortifications::step;
use super::{Kingdom, Sent, kingdom};
use crate::brain::absorb;

use crate::tests::fake::{building, enemy};
use crate::view::Tile;

fn lumber_camp(realm: &mut Kingdom, tile: Tile) {
    realm
        .world
        .buildings
        .push(building(900, BuildingKind::LumberCamp, tile));
}

fn raider(realm: &mut Kingdom, tile: Tile) {
    realm.world.enemies = vec![enemy(999, UnitKind::Militia, tile)];
}

#[test]
fn test_local_loss_allows_defences_then_expires_without_funding_remote_losses() {
    for (tile, mine, expected) in [
        ((75, 55), true, true),
        ((800, 800), true, false),
        ((75, 55), false, false),
    ] {
        let mut realm = kingdom(40, 1);
        lumber_camp(&mut realm, (76, 52));
        let tape = realm.tape();
        let died = [Event::UnitDied {
            id: EntityId(9),
            kind: UnitKind::Spearman,
            owner: PlayerId(if mine { 0 } else { 1 }),
            mine,
            tile: TileCoord::new(tile.0, tile.1),
        }];
        {
            let mut ctx = realm.ctx_with(&died);
            absorb(&mut ctx);
            step(&mut ctx);
        }
        assert_eq!(
            !tape.orders().builds().is_empty(),
            expected,
            "{tile:?} {mine}"
        );
        let before = tape.orders().builds().len();
        realm.board.plans.clear();
        realm.world.tick += realm.ticks(20 * 60);
        let mut ctx = realm.ctx();
        step(&mut ctx);
        assert_eq!(
            tape.orders().builds().len(),
            before,
            "old losses cannot fund permanent spending"
        );
    }
}

#[test]
fn test_remote_camp_under_attack_gets_its_own_tower_without_a_threatened_town_center() {
    let mut realm = kingdom(60, 1);
    realm
        .world
        .buildings
        .push(building(900, BuildingKind::LumberCamp, (250, 52)));
    raider(&mut realm, (255, 55));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    step(&mut ctx);
    let towers = tape.orders().towers();
    assert!(
        towers.first().is_some_and(|t| (t.0 - 250).abs() < 15),
        "a threatened remote site authorises its own tower: {towers:?}"
    );
}

#[test]
fn lost_buildings_alert_the_last_known_cell_until_the_deadline() {
    use crate::play::fortification::threat::observe;
    let mut realm = kingdom(40, 1);
    let kind = BuildingKind::LumberCamp;
    realm.world.buildings.extend([
        building(901, kind, (200, 200)),
        building(900, kind, (400, 400)),
        building(901, kind, (75, 55)),
    ]);
    let previous: std::collections::BTreeMap<_, _> = realm
        .world
        .buildings
        .iter()
        .map(|b| (b.id, b.center()))
        .collect();
    observe(&mut realm.ctx());
    realm.world.buildings.retain(|b| b.id < 900);
    let lost =
        [(900, false), (901, true), (902, true)].map(|(id, mine)| Event::BuildingDestroyed {
            id: EntityId(id),
            kind,
            owner: PlayerId(u16::from(!mine)),
            mine,
        });
    observe(&mut realm.ctx_with(&lost));
    let (x, y) = previous[&901];
    let side = realm.config.fort_alert_cell;
    let cell = (x.div_euclid(side), y.div_euclid(side));
    let until = realm.world.tick + realm.ticks(realm.config.fort_threat_seconds);
    assert_eq!(
        realm.board.defence_alerts,
        std::collections::BTreeMap::from([(cell, until)])
    );
    realm.world.tick = until - 1;
    observe(&mut realm.ctx());
    assert_eq!(realm.board.defence_alerts.get(&cell), Some(&until));
    realm.world.tick = until;
    observe(&mut realm.ctx());
    assert!(realm.board.defence_alerts.is_empty());
}
