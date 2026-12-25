//! A lumber camp whose trees run out under their cutters (#2529): a mate who
//! empties a tree leaves the work on the other's trip to count at the next one.
use super::office_mode::{FAR, TOWN, look};
use super::*;
use crate::game_world::tests::far_orders::wide_world;

const CUTTERS: i32 = 8;

/// Wood banked, wood in hand and wood taken out of the trees after 25 minutes
/// of two cutters a tree beside a Lumber Camp. They carry 20, so a tree of 100
/// is five loads and one of its two cutters is always left part way.
fn lumber_camp(watched: bool) -> (u32, u32, u32) {
    let mut w = wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let mut trees = Vec::new();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in TOWN.x + 14..TOWN.x + 23 {
            for y in TOWN.y - 6..TOWN.y + 8 {
                let node =
                    ResourceNode::starting(TileCoord::new(x, y), ResourceKind::Wood).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                trees.push(node);
            }
        }
    }
    let camp = aoe_core::TileRect::from_xywh(TOWN.x + 9, TOWN.y, 2, 2);
    w.insert_building(player, BuildingKind::LumberCamp, camp, true)
        .unwrap();
    w.prepare_navigation(&|| false).unwrap();
    w.economy.players.get_mut(&player).unwrap().researched |=
        crate::Tech::Wheelbarrow.bit() | crate::Tech::HandCart.bit();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, if watched { TOWN } else { FAR });
    let standing = |w: &GameWorld| {
        trees
            .iter()
            .map(|tree| u32::from(w.resource_remaining(tree.id).unwrap()))
            .sum::<u32>()
    };
    let full = standing(&w);
    let before = w.player_economy(player).unwrap().stockpile.wood;
    let mut ids = Vec::new();
    for n in 0..CUTTERS {
        let at = TileCoord::new(TOWN.x + 12, TOWN.y - 3 + n);
        let id = w
            .spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
        // The first column faces the camp; two cutters share each tree.
        let tree = trees[(n / 2 * 3 + 2) as usize];
        w.issue_gather(player, id, tree.id).unwrap();
        ids.push(id);
    }
    let ticks = 1_500 * w.config.tick_hz;
    advance(&mut w, ticks);
    let banked = w.player_economy(player).unwrap().stockpile.wood - before;
    let in_hand = ids
        .iter()
        .filter_map(|&id| w.unit(id).unwrap().carried)
        .map(|load| u32::from(load.amount))
        .sum();
    (banked, in_hand, full - standing(&w))
}

#[test]
fn an_unwatched_camp_keeps_the_work_on_a_tree_a_mate_emptied() {
    let watched = lumber_camp(true);
    let unwatched = lumber_camp(false);
    for (banked, in_hand, taken) in [watched, unwatched] {
        assert!(taken >= 1_000, "only {taken} wood cut: no trees ran out");
        assert!(
            banked + in_hand <= taken,
            "banked {banked} and in hand {in_hand} from {taken} cut"
        );
    }
    let gap = (f64::from(unwatched.0) - f64::from(watched.0)) / f64::from(watched.0);
    assert!(
        gap.abs() <= 0.08,
        "wood: unwatched {} against watched {} ({:+.1}%)",
        unwatched.0,
        watched.0,
        gap * 100.0
    );
}
