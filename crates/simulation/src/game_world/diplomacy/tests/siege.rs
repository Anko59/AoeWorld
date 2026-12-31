//! Hits only damage; soldiers standing at a weak seat take it.
use super::{FIRST, SECOND, at, world};
use crate::{BuildingKind, DamageKind, DiplomaticStance, GameWorld, UnitKind};
use aoe_core::{CombatStance, ConquestKind, EntityId, PlayerId, TileCoord};

const THIRD: PlayerId = PlayerId(2);

/// SECOND has his home at (190, 30) and an outlying town at (120, 120).
pub(super) fn scene() -> (GameWorld, EntityId) {
    let mut w = world();
    let town = w
        .place_town_center(SECOND, TileCoord::new(120, 120))
        .unwrap();
    (w, town)
}

pub(super) fn soldier(w: &mut GameWorld, player: PlayerId, x: i32, y: i32) -> EntityId {
    let id = w.spawn_militia(player, at(x, y)).unwrap();
    w.issue_stance(player, &[id], CombatStance::NoAttack)
        .unwrap();
    id
}

pub(super) fn set_hp(w: &mut GameWorld, seat: EntityId, hp: u16) {
    w.building_mut(seat).unwrap().hp = hp;
    w.watch_seat(seat);
}

pub(super) fn seconds(w: &mut GameWorld, n: u64) {
    for _ in 0..n * u64::from(w.config.tick_hz) {
        w.advance();
    }
}

fn hit(w: &mut GameWorld, from: (EntityId, PlayerId), target: EntityId, damage: u16) {
    w.resolve_hit(from, target, damage, 0, DamageKind::Melee, &mut Vec::new());
    w.advance();
}

fn progress(w: &GameWorld, seat: EntityId) -> u8 {
    w.occupation(seat).map_or(0, |(_, seconds)| seconds)
}

#[test]
fn hits_never_hand_a_seat_over_and_zero_health_destroys_it() {
    let (mut w, town) = scene();
    let max = w.building(town).unwrap().max_hp;
    let attacker = soldier(&mut w, FIRST, 60, 60);
    // Far from the seat: nobody occupies it, so nobody may own it but SECOND.
    set_hp(&mut w, town, max / 3);
    for _ in 0..10 {
        hit(&mut w, (attacker, FIRST), town, 8);
        assert_eq!(w.building(town).unwrap().player, SECOND);
    }
    w.issue_raze(FIRST, town, true).ok();
    hit(&mut w, (attacker, FIRST), town, 10_000);
    assert!(w.building(town).is_none());
    assert_eq!(w.counters()["seats_razed"], 1);
    assert_eq!(w.counters()["domains_captured"], 0);
    assert_eq!(w.surrendered_to(SECOND), None);
}

#[test]
fn twenty_unopposed_seconds_take_a_weak_seat_and_its_health_stays() {
    let (mut w, town) = scene();
    let half = w.building(town).unwrap().max_hp / 2;
    soldier(&mut w, FIRST, 118, 121);
    set_hp(&mut w, town, half);
    seconds(&mut w, 19);
    assert_eq!(w.building(town).unwrap().player, SECOND);
    assert!(progress(&w, town) >= 18);
    assert!(w.building(town).unwrap().seat.progress > 0);
    seconds(&mut w, 2);
    let site = w.building(town).unwrap();
    assert_eq!((site.player, site.hp), (FIRST, half));
    assert_eq!(site.seat.progress, 0);
    assert_eq!(w.counters()["domains_captured"], 1);
    assert!(
        w.conquest_events()
            .iter()
            .any(|e| e.kind == ConquestKind::SeatCaptured)
    );
}

/// However empty, a healthy town does not change hands to whoever walks past.
#[test]
fn a_seat_above_half_health_is_never_taken() {
    let (mut w, town) = scene();
    let max = w.building(town).unwrap().max_hp;
    soldier(&mut w, FIRST, 118, 121);
    for hp in [max, max / 2 + 1] {
        set_hp(&mut w, town, hp);
        seconds(&mut w, 25);
        assert_eq!(w.building(town).unwrap().player, SECOND);
        assert_eq!(progress(&w, town), 0);
    }
}

#[test]
fn defenders_stop_the_count_which_then_drains_and_resumes() {
    let (mut w, town) = scene();
    let half = w.building(town).unwrap().max_hp / 2;
    soldier(&mut w, FIRST, 118, 121);
    set_hp(&mut w, town, half);
    seconds(&mut w, 10);
    let before = progress(&w, town);
    assert!(before >= 9);
    let defender = soldier(&mut w, SECOND, 127, 121);
    seconds(&mut w, 5);
    assert!(progress(&w, town) < before);
    seconds(&mut w, 15);
    assert_eq!(progress(&w, town), 0);
    assert_eq!(w.building(town).unwrap().player, SECOND);
    w.issue_delete(SECOND, &[defender]).unwrap();
    seconds(&mut w, 22);
    assert_eq!(w.building(town).unwrap().player, FIRST);
}

#[test]
fn two_attackers_take_nothing_unless_they_are_allies() {
    let (mut w, town) = scene();
    w.place_town_center(THIRD, TileCoord::new(30, 200)).unwrap();
    w.introduce(FIRST, THIRD);
    w.introduce(SECOND, THIRD);
    let half = w.building(town).unwrap().max_hp / 2;
    soldier(&mut w, FIRST, 118, 121);
    soldier(&mut w, THIRD, 126, 121);
    soldier(&mut w, THIRD, 126, 122);
    set_hp(&mut w, town, half);
    seconds(&mut w, 30);
    assert_eq!(w.building(town).unwrap().player, SECOND);
    assert_eq!(progress(&w, town), 0);
    for (a, b) in [(FIRST, THIRD), (THIRD, FIRST)] {
        w.set_diplomatic_stance(a, b, DiplomaticStance::Ally)
            .unwrap();
    }
    seconds(&mut w, 22);
    assert_eq!(w.building(town).unwrap().player, THIRD, "the larger party");
}

#[test]
fn a_manager_holds_a_seat_down_to_a_quarter_and_dies_when_it_is_taken() {
    let (mut w, town) = scene();
    let steward = w
        .spawn_kind(SECOND, UnitKind::Steward, at(119, 120))
        .unwrap();
    w.issue_garrison(SECOND, steward, town).unwrap();
    w.advance();
    let max = w.building(town).unwrap().max_hp;
    // The garrisoned town shoots, so each look gets a fresh soldier.
    for hp in [max / 2, max / 4 + 1] {
        soldier(&mut w, FIRST, 118, 123);
        set_hp(&mut w, town, hp);
        seconds(&mut w, 25);
        assert_eq!(w.building(town).unwrap().player, SECOND);
    }
    for x in 118..121 {
        soldier(&mut w, FIRST, x, 123);
    }
    set_hp(&mut w, town, max / 4);
    seconds(&mut w, 22);
    assert_eq!(w.building(town).unwrap().player, FIRST);
    assert_eq!(w.unit(steward).map_or(0, |u| u.hp), 0);
}

#[test]
fn soldiers_hold_their_fire_below_a_quarter_until_told_to_raze() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    set_hp(&mut w, town, low);
    let attackers: Vec<_> = (0..4)
        .map(|n| w.spawn_militia(FIRST, at(119, 120 + n)).unwrap())
        .collect();
    for &id in &attackers {
        w.issue_attack(FIRST, id, town).unwrap();
    }
    seconds(&mut w, 8);
    assert_eq!(w.building(town).unwrap().hp, low);
    assert!(w.building(town).unwrap().seat.held);
    assert!(
        attackers
            .iter()
            .all(|&id| w.unit(id).unwrap().attack_target == Some(town))
    );
    w.issue_raze(FIRST, town, true).unwrap();
    assert_eq!(w.building(town).unwrap().seat.razers, vec![FIRST]);
    seconds(&mut w, 25);
    assert!(
        w.building(town).is_none_or(|b| b.player == SECOND),
        "an army told to raze does not take the seat"
    );
    assert!(w.building(town).is_none_or(|b| b.hp < low));
    assert!(w.issue_raze(SECOND, town, true).is_err());
}

#[test]
fn an_alliance_ends_an_order_to_raze() {
    let (mut w, town) = scene();
    w.set_fog_disabled(true);
    w.issue_raze(FIRST, town, true).unwrap();
    for (a, b) in [(FIRST, SECOND), (SECOND, FIRST)] {
        w.set_diplomatic_stance(a, b, DiplomaticStance::Ally)
            .unwrap();
    }
    seconds(&mut w, 2);
    assert!(w.building(town).unwrap().seat.razers.is_empty());
}

/// The villager in sight does not draw the soldiers off the town they hold.
#[test]
fn soldiers_holding_fire_keep_their_order_beside_a_villager() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    set_hp(&mut w, town, low);
    w.spawn_kind(SECOND, UnitKind::Villager, at(119, 126))
        .unwrap();
    let attacker = w.spawn_militia(FIRST, at(119, 121)).unwrap();
    w.issue_attack(FIRST, attacker, town).unwrap();
    seconds(&mut w, 8);
    assert_eq!(w.unit(attacker).unwrap().attack_target, Some(town));
}

/// A Monk in the way does not hide the soldier behind him from the besiegers.
#[test]
fn soldiers_holding_fire_turn_on_defenders_who_come() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    set_hp(&mut w, town, low);
    let attacker = w.spawn_militia(FIRST, at(119, 121)).unwrap();
    w.issue_attack(FIRST, attacker, town).unwrap();
    seconds(&mut w, 2);
    w.spawn_kind(SECOND, UnitKind::Villager, at(117, 121))
        .unwrap();
    let defender = soldier(&mut w, SECOND, 116, 121);
    let mut turned = false;
    for _ in 0..3 * w.config.tick_hz {
        w.advance();
        turned |= w.unit(attacker).unwrap().attack_target == Some(defender);
    }
    // He leaves the town for them; a man in reach may draw his next blow.
    assert!(turned);
    assert_ne!(w.unit(attacker).unwrap().attack_target, Some(town));
}

#[test]
fn razing_an_outlying_seat_kills_its_manager_and_leaves_the_realm() {
    let (mut w, town) = scene();
    let steward = w
        .spawn_kind(SECOND, UnitKind::Steward, at(119, 120))
        .unwrap();
    w.issue_garrison(SECOND, steward, town).unwrap();
    w.advance();
    let attacker = soldier(&mut w, FIRST, 60, 60);
    hit(&mut w, (attacker, FIRST), town, 10_000);
    assert!(w.building(town).is_none());
    assert_eq!(w.unit(steward).map_or(0, |u| u.hp), 0);
    assert_eq!(w.surrendered_to(SECOND), None);
}

#[test]
fn a_ram_holding_fire_keeps_its_order_when_defenders_come() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    set_hp(&mut w, town, low);
    let ram = w
        .spawn_kind(FIRST, UnitKind::BatteringRam, at(119, 121))
        .unwrap();
    w.issue_attack(FIRST, ram, town).unwrap();
    soldier(&mut w, SECOND, 116, 121);
    seconds(&mut w, 5);
    assert_eq!(w.unit(ram).unwrap().attack_target, Some(town));
}

/// A gun beyond the ring still draws the man it shoots at.
#[test]
fn a_soldier_holding_fire_answers_a_shooter_outside_the_ring() {
    let (mut w, town) = scene();
    w.set_fog_disabled(true);
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    set_hp(&mut w, town, low);
    let knight = w
        .spawn_kind(FIRST, UnitKind::Paladin, at(119, 121))
        .unwrap();
    w.issue_attack(FIRST, knight, town).unwrap();
    seconds(&mut w, 2);
    let gun = w
        .spawn_kind(SECOND, UnitKind::BombardCannon, at(108, 121))
        .unwrap();
    let mut answered = false;
    for _ in 0..15 * w.config.tick_hz {
        w.advance();
        answered |= w.unit(knight).is_some_and(|u| u.attack_target == Some(gun));
    }
    assert!(answered);
}

#[test]
fn a_volley_of_a_whole_file_stops_below_a_quarter_unless_razing() {
    let (mut w, town) = scene();
    w.set_fog_disabled(true);
    let max = w.building(town).unwrap().max_hp;
    let floor = (max - 1) / 4;
    assert_eq!(w.held_back(FIRST, town, 0), floor);
    assert_eq!(w.held_back(FIRST, town, max / 2), max / 2);
    w.issue_raze(FIRST, town, true).unwrap();
    assert_eq!(w.held_back(FIRST, town, 0), 0);
}

#[test]
fn an_unordered_army_takes_the_town_it_battered() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 + 2;
    for n in 0..6 {
        w.spawn_militia(FIRST, at(117, 119 + n)).unwrap();
    }
    set_hp(&mut w, town, low);
    seconds(&mut w, 40);
    assert_eq!(w.building(town).unwrap().player, FIRST);
}

#[test]
fn a_contested_zombie_town_is_gone_within_a_minute_and_a_half() {
    for rival in [false, true] {
        let (mut w, town) = scene();
        if rival {
            w.place_town_center(THIRD, TileCoord::new(30, 200)).unwrap();
            w.introduce(FIRST, THIRD);
            w.introduce(SECOND, THIRD);
            soldier(&mut w, THIRD, 133, 121);
        } else {
            soldier(&mut w, SECOND, 133, 121);
        }
        set_hp(&mut w, town, 60);
        for n in 0..6 {
            let id = w.spawn_militia(FIRST, at(119, 119 + n)).unwrap();
            w.issue_attack(FIRST, id, town).unwrap();
        }
        seconds(&mut w, 20);
        let hp = w.building(town).map(|b| b.hp).expect("held at first");
        // With nobody of its owner there, the fire takes some of it.
        assert_eq!(hp == 60, !rival);
        seconds(&mut w, 70);
        // A lone defender may fall to them, and the town with him: it is
        // no longer its owner's either way. With two attackers it is razed.
        let left = w.building(town).map(|b| (b.player, b.hp));
        assert!(
            left.is_none_or(|(owner, _)| owner == FIRST && !rival),
            "rival {rival} left {left:?}"
        );
    }
}

#[test]
fn razing_the_capital_around_the_king_or_the_last_seat_brings_the_kingdom() {
    for with_king in [true, false] {
        let (mut w, town) = scene();
        let home = w
            .player_buildings_of(SECOND, BuildingKind::TownCenter)
            .map(|b| b.id)
            .find(|&id| id != town)
            .unwrap();
        let attacker = soldier(&mut w, FIRST, 60, 60);
        if with_king {
            let king = w.spawn_kind(SECOND, UnitKind::King, at(189, 30)).unwrap();
            w.issue_garrison(SECOND, king, home).unwrap();
            w.advance();
            hit(&mut w, (attacker, FIRST), home, 10_000);
            assert_eq!(w.surrendered_to(SECOND), Some(FIRST));
            assert!(w.unit(king).is_none_or(|u| u.hp == 0));
            assert_eq!(w.building(town).unwrap().player, FIRST);
        } else {
            hit(&mut w, (attacker, FIRST), home, 10_000);
            assert_eq!(w.surrendered_to(SECOND), None);
            hit(&mut w, (attacker, FIRST), town, 10_000);
            assert_eq!(w.surrendered_to(SECOND), Some(FIRST));
        }
    }
}

#[test]
fn occupying_the_last_seat_brings_the_kingdom() {
    let mut w = world();
    let home = w
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    soldier(&mut w, FIRST, 188, 31);
    set_hp(&mut w, home, 100);
    seconds(&mut w, 22);
    assert_eq!(w.surrendered_to(SECOND), Some(FIRST));
    assert_eq!(w.building(home).unwrap().player, FIRST);
}

#[test]
fn a_save_in_the_middle_of_an_occupation_goes_on_the_same() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    soldier(&mut w, FIRST, 118, 121);
    set_hp(&mut w, town, low);
    seconds(&mut w, 9);
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(loaded.occupation(town), w.occupation(town));
    assert_eq!(
        loaded.building(town).unwrap().seat,
        w.building(town).unwrap().seat
    );
    for _ in 0..15 * u64::from(w.config.tick_hz) {
        w.advance();
        loaded.advance();
        assert_eq!(w.occupation(town), loaded.occupation(town));
        assert_eq!(
            w.building(town).unwrap().player,
            loaded.building(town).unwrap().player
        );
    }
    assert_eq!(loaded.building(town).unwrap().player, FIRST);
}

/// A converted old save has no sieges: its damaged seats are watched again.
#[test]
fn a_loaded_quarter_health_seat_without_a_siege_is_watched() {
    let (mut w, town) = scene();
    let quarter = w.building(town).unwrap().max_hp / 4;
    soldier(&mut w, FIRST, 118, 121);
    set_hp(&mut w, town, quarter);
    let mut save = w.snapshot([0; 32]).unwrap();
    save.conquests.sieges.clear();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    seconds(&mut loaded, 22);
    assert_eq!(loaded.building(town).unwrap().player, FIRST);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn sieges_end_the_same_on_one_and_six_workers() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, town) = scene();
                let low = w.building(town).unwrap().max_hp / 4 + 4;
                for n in 0..12 {
                    w.spawn_militia(FIRST, at(116, 116 + n)).unwrap();
                    w.spawn_militia(SECOND, at(140, 116 + n)).unwrap();
                }
                set_hp(&mut w, town, low);
                (0..45)
                    .map(|_| {
                        seconds(&mut w, 1);
                        w.canonical_hash()
                    })
                    .collect::<Vec<_>>()
            })
    };
    assert_eq!(run(1), run(6));
}
