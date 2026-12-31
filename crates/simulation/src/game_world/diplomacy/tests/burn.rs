//! A ruin nobody looks after burns down.
use super::siege::{scene, seconds, set_hp, soldier};
use super::{FIRST, SECOND, at};
use aoe_core::PlayerId;

const THIRD: PlayerId = PlayerId(2);
use crate::UnitKind;
use aoe_core::TileCoord;

#[test]
fn an_abandoned_ruin_burns_down_within_five_minutes() {
    let (mut w, town) = scene();
    let low = w.building(town).unwrap().max_hp / 4 - 1;
    set_hp(&mut w, town, low);
    seconds(&mut w, 100);
    let half_way = w.building(town).unwrap().hp;
    assert!(half_way < low && half_way > 0);
    seconds(&mut w, 200);
    assert!(w.building(town).is_none());
    assert_eq!(w.counters()["seats_razed"], 1);
}

#[test]
fn a_soldier_a_manager_a_quarter_or_the_last_seat_keeps_it_standing() {
    for case in ["soldier", "manager", "quarter", "last"] {
        let (mut w, mut town) = scene();
        let max = w.building(town).unwrap().max_hp;
        let mut low = max / 4 - 1;
        match case {
            "soldier" => {
                soldier(&mut w, SECOND, 118, 121);
            }
            "manager" => {
                let steward = w
                    .spawn_kind(SECOND, UnitKind::Steward, at(119, 120))
                    .unwrap();
                w.issue_garrison(SECOND, steward, town).unwrap();
                w.advance();
            }
            "quarter" => low = max / 4,
            _ => {
                town = w.place_town_center(THIRD, TileCoord::new(30, 200)).unwrap();
                w.introduce(FIRST, THIRD);
            }
        }
        set_hp(&mut w, town, low);
        seconds(&mut w, 30);
        assert_eq!(w.building(town).map(|b| b.hp), Some(low), "{case}");
    }
}

#[test]
fn villagers_inside_a_burning_ruin_come_out() {
    let (mut w, town) = scene();
    let villager = w
        .spawn_kind(SECOND, UnitKind::Villager, at(119, 120))
        .unwrap();
    w.issue_garrison(SECOND, villager, town).unwrap();
    w.advance();
    set_hp(&mut w, town, 8);
    seconds(&mut w, 5);
    assert!(w.building(town).is_none());
    assert!(w.unit(villager).is_some_and(|u| u.hp > 0));
}
