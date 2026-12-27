use crate::{BuildingKind, GameWorld, Terrain};
use aoe_core::{BridgeSpan, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

const COMPUTER: PlayerId = PlayerId(0);
const PERSON: PlayerId = PlayerId(1);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A yard of one row of five tiles from (x, y), walled in but for `gap`.
fn yard(w: &mut GameWorld, player: PlayerId, (x, y): (i32, i32), gap: Option<(i32, i32)>) {
    for wy in y - 1..=y + 1 {
        for wx in x - 1..=x + 5 {
            let inside = wy == y && (x..x + 5).contains(&wx);
            if !inside && gap != Some((wx, wy)) {
                let rect = TileRect::from_xywh(wx, wy, 1, 1);
                w.insert_building(player, BuildingKind::PalisadeWall, rect, true)
                    .unwrap();
            }
        }
    }
}

#[test]
fn only_idle_villagers_without_any_way_out_are_shut_in() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_human_seats(&[PERSON]);
    yard(&mut w, COMPUTER, (20, 20), None);
    yard(&mut w, COMPUTER, (20, 40), Some((25, 40)));
    yard(&mut w, PERSON, (20, 60), None);
    let aboard = w.spawn_villager(COMPUTER, at(22, 20)).unwrap();
    w.economy.embarked.insert(aboard, aboard);
    for (player, x, y) in [
        (COMPUTER, 20, 20),
        (COMPUTER, 23, 20),
        (COMPUTER, 21, 40),
        (COMPUTER, 60, 60),
        (PERSON, 22, 60),
    ] {
        w.spawn_villager(player, at(x, y)).unwrap();
    }
    // A soldier in the closed yard is no villager.
    w.spawn_militia(COMPUTER, at(24, 20)).unwrap();
    let census = w.state_census();
    assert_eq!(census.idle_villagers, 6);
    assert_eq!(census.villagers_shut_in, 2);
    assert_eq!(census.people_villagers_shut_in, 1);

    // One wall down, and nobody of the computer player is shut in any more.
    let wall = w.building_at_tile(TileCoord::new(25, 20)).unwrap();
    w.remove_building(wall);
    assert_eq!(w.state_census().villagers_shut_in, 0);
}

/// A river seven tiles wide. Whoever stands on a deck over it is shut in until
/// the bridge leads to a bank, straight or slantwise.
#[test]
fn a_bridge_is_a_way_out() {
    for end in [TileCoord::new(92, 150), TileCoord::new(92, 158)] {
        let mut w = crate::game_world::terrain_fixtures::build("river").world;
        let span = BridgeSpan::new(TileCoord::new(84, 150), end).unwrap();
        let deck = [span.tiles()[4]];
        assert_eq!(w.shut_in(COMPUTER, &deck), 1);
        let Terrain::Map { overlay, .. } = &mut w.terrain else {
            unreachable!()
        };
        overlay.add_bridge(span).unwrap();
        assert_eq!(w.shut_in(COMPUTER, &deck), 0, "{end:?}");
    }
}
