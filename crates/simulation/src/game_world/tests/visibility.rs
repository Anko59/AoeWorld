use super::*;
use crate::{Tech, TileVisibility, UnitKind};
mod foundations;
mod placement;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn remembered_building_keeps_last_seen_state_until_revisited() {
    let mut w = world();
    let scout = w.spawn_unit(PlayerId(0), at(64, 64)).unwrap();
    w.place_town_center(PlayerId(1), TileCoord::new(65, 65))
        .unwrap();
    w.advance();
    let remembered = w.known_buildings(PlayerId(0));
    assert_eq!(remembered.len(), 1);
    w.issue_move(scout, at(20, 20)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    assert_eq!(
        w.visibility(PlayerId(0), remembered[0].footprint.min),
        TileVisibility::Explored
    );
    let id = remembered[0].id;
    w.building_mut(id).unwrap().hp -= 100;
    w.building_mut(id).unwrap().age = crate::Age::Feudal;
    let owner = w.economy.players.get_mut(&PlayerId(1)).unwrap();
    owner.age = crate::Age::Feudal;
    owner.researched |= Tech::FeudalAge.bit();
    w.advance();
    assert_eq!(w.known_buildings(PlayerId(0))[0].hp, remembered[0].hp);
    assert_eq!(w.known_buildings(PlayerId(0))[0].age, crate::Age::Dark);
    w.issue_move(scout, at(64, 64)).unwrap();
    for _ in 0..700 {
        w.advance();
    }
    assert_eq!(w.known_buildings(PlayerId(0))[0].age, crate::Age::Feudal);
}

#[test]
fn overlapping_observers_and_death_preserve_only_living_sight() {
    let mut w = world();
    let a = w.spawn_villager(PlayerId(0), at(20, 20)).unwrap();
    let b = w.spawn_villager(PlayerId(0), at(21, 20)).unwrap();
    let tile = TileCoord::new(20, 20);
    w.kill_unit(w.lookup[&a]);
    assert_eq!(w.visibility(PlayerId(0), tile), TileVisibility::Visible);
    w.kill_unit(w.lookup[&b]);
    assert_eq!(w.visibility(PlayerId(0), tile), TileVisibility::Explored);
}
