//! A remembered building that is destroyed leaves memory by sight, not by luck.
use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn remembers(w: &GameWorld, player: PlayerId, id: EntityId) -> bool {
    w.known_buildings(player).iter().any(|b| b.id == id)
}

/// Player 0 sees player 1's town center, then loses sight of it.
fn remembered_then_unwatched() -> (GameWorld, EntityId) {
    let mut w = world();
    let scout = w.spawn_unit(PlayerId(0), at(64, 64)).unwrap();
    let id = w
        .place_town_center(PlayerId(1), TileCoord::new(65, 65))
        .unwrap();
    w.advance();
    assert!(remembers(&w, PlayerId(0), id));
    w.remove_unit(scout);
    w.advance();
    assert!(
        remembers(&w, PlayerId(0), id),
        "fogged buildings stay remembered"
    );
    (w, id)
}

#[test]
fn a_destroyed_building_is_forgotten_by_its_owner_then_by_witnesses_on_revisiting() {
    for toggle_fog in [false, true] {
        let (mut w, id) = remembered_then_unwatched();
        w.remove_building(id);
        assert!(!remembers(&w, PlayerId(1), id));
        if toggle_fog {
            w.set_fog_disabled(true);
            w.set_fog_disabled(false);
        }
        w.advance();
        assert!(!remembers(&w, PlayerId(1), id));
        assert!(remembers(&w, PlayerId(0), id), "last sighting stays");
        let tile = if toggle_fog { 65 } else { 64 };
        w.spawn_unit(PlayerId(0), at(tile, tile)).unwrap();
        w.advance();
        assert!(!remembers(&w, PlayerId(0), id));
    }
}

#[test]
fn re_enabling_fog_does_not_keep_players_who_lost_sight_as_watchers() {
    let (mut w, id) = remembered_then_unwatched();
    let before = w.known_buildings(PlayerId(0));
    w.set_fog_disabled(true);
    w.set_fog_disabled(false);
    w.building_mut(id).unwrap().hp -= 100;
    w.advance();
    let after = w.known_buildings(PlayerId(0));
    assert_eq!(after[0].hp, before[0].hp, "unseen damage stays unseen");
}
