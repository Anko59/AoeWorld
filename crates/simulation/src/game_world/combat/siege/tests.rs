//! Track A mechanics: one test per mechanic, values from aoe2techtree data.json.
use crate::{Age, BuildingKind, GameWorld, MarketPrices, PlayerEconomy, Stockpile, Tech, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn advance(w: &mut GameWorld, ticks: u32) {
    for _ in 0..ticks {
        w.advance();
    }
}

fn imperial(researched: &[Tech]) -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    for player in [PlayerId(0), PlayerId(1)] {
        w.economy.players.insert(
            player,
            PlayerEconomy {
                reserve: Default::default(),
                player,
                stockpile: Stockpile {
                    food: 10_000,
                    wood: 10_000,
                    gold: 10_000,
                    stone: 10_000,
                },
                population_used: 0,
                upkeep_remainder: 0,
                upkeep_shortage: false,
                upkeep_slow_ticks: 0,
                wood_remainder: 0,
                wood_short_seconds: 0,
                population_cap: 200,
                age: Age::Imperial,
                researched: [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
                    .iter()
                    .chain(researched)
                    .fold(0, |bits, t| bits | t.bit()),
                market_prices: MarketPrices::default(),
            },
        );
    }
    w
}

fn hp(w: &GameWorld, id: EntityId) -> u16 {
    w.unit(id).map_or(0, |u| u.hp)
}

#[test]
fn scorpion_bolts_pass_through_every_enemy_on_their_line() {
    let mut w = imperial(&[]);
    let scorpion = w
        .spawn_kind(PlayerId(0), UnitKind::Scorpion, at(100, 100))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(106, 100))
        .unwrap();
    let between = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(103, 100))
        .unwrap();
    let beside = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(103, 104))
        .unwrap();
    let friend = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(104, 100))
        .unwrap();
    // Hold everyone in place so the line geometry stays exact.
    let still = aoe_core::CombatStance::NoAttack;
    w.issue_stance(PlayerId(1), &[target, between, beside], still)
        .unwrap();
    w.issue_stance(PlayerId(0), &[friend], still).unwrap();
    w.issue_attack(PlayerId(0), scorpion, target).unwrap();
    for _ in 0..80 {
        if hp(&w, target) < 40 {
            break;
        }
        w.advance();
    }
    assert!(hp(&w, target) < 40, "target hit");
    assert!(hp(&w, between) < 40, "the unit on the line is hit");
    assert_eq!(hp(&w, beside), 40, "a unit off the line is spared");
    assert_eq!(hp(&w, friend), 40, "bolts pass friendly units");
}

#[test]
fn trebuchets_unpack_before_firing_and_pack_to_move() {
    let mut w = imperial(&[]);
    let castle = w
        .insert_building(
            PlayerId(1),
            BuildingKind::Castle,
            TileRect::from_xywh(120, 100, 4, 4),
            true,
        )
        .unwrap();
    let treb = w
        .spawn_kind(PlayerId(0), UnitKind::Trebuchet, at(108, 101))
        .unwrap();
    let before = w.building(castle).unwrap().hp;
    w.issue_attack(PlayerId(0), treb, castle).unwrap();
    let hz = w.config.tick_hz;
    let transform = crate::trebuchet_transform_ticks(hz) as u32;
    advance(&mut w, 2);
    assert_eq!(w.unit(treb).unwrap().kind, UnitKind::TrebuchetUnpacked);
    advance(&mut w, transform - 4);
    assert_eq!(
        w.building(castle).unwrap().hp,
        before,
        "no shot while unpacking"
    );
    advance(&mut w, hz * 6);
    assert!(w.building(castle).unwrap().hp < before, "the boulder lands");
    let emplacement = w.unit(treb).unwrap().position;
    w.issue_move(treb, at(100, 101)).unwrap();
    for _ in 0..transform {
        advance(&mut w, 1);
        let unit = w.unit(treb).unwrap();
        assert_eq!(unit.position, emplacement, "cannot move while packing");
    }
    advance(&mut w, hz);
    let unit = w.unit(treb).unwrap();
    assert_eq!(unit.kind, UnitKind::Trebuchet);
    assert_ne!(
        unit.position, emplacement,
        "the accepted move starts after packing"
    );
}

#[test]
fn tournament_scorpion_spares_other_realms_at_peace() {
    use aoe_core::DiplomaticStance::{Ally, Neutral};
    let mut w = imperial(&[]);
    let shooter = w
        .spawn_kind(PlayerId(0), UnitKind::Scorpion, at(100, 100))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(106, 100))
        .unwrap();
    let still = aoe_core::CombatStance::NoAttack;
    w.issue_stance(PlayerId(1), &[target], still).unwrap();
    let friends =
        [(PlayerId(2), Ally, 102), (PlayerId(3), Neutral, 104)].map(|(player, stance, x)| {
            w.insert_building(
                player,
                BuildingKind::TownCenter,
                TileRect::from_xywh((x - 100) * 10, 40, 4, 4),
                true,
            )
            .unwrap();
            w.set_diplomatic_stance(PlayerId(0), player, stance)
                .unwrap();
            let id = w.spawn_kind(player, UnitKind::Militia, at(x, 100)).unwrap();
            w.issue_stance(player, &[id], still).unwrap();
            id
        });
    w.issue_attack(PlayerId(0), shooter, target).unwrap();
    advance(&mut w, 80);
    assert!(hp(&w, target) < 40);
    assert_eq!(friends.map(|id| hp(&w, id)), [40, 40]);
}
