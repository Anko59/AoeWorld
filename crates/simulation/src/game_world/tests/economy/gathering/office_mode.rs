//! Office mode, first slices (#1370 B2a, B2b): a woodcutter no person
//! watches delivers at its trip rate and walks neither to work nor home. Like the 11-25 experiment (#978): 20 villagers
//! cut a forest 4, 8 or 16 tiles from their Town Center for 6,000 ticks,
//! once under a person's view and once out of it.
use super::*;
use crate::HumanView;
use crate::game_world::tests::far_orders::wide_world;

pub(super) const TOWN: TileCoord = TileCoord::new(200, 200);
pub(super) const VILLAGERS: i32 = 20;

/// 20 villagers ordered to a forest `distance` tiles east of their Town
/// Center, beside which they stand; a person at seat 1 looks at the camp
/// when `watched`, else far away.
pub(super) fn camp_world(distance: i32, watched: bool) -> (GameWorld, Vec<EntityId>) {
    let mut w = wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let east = TOWN.x + 4 + distance;
    let mut trees = Vec::new();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in east..east + 4 {
            for y in TOWN.y - 8..TOWN.y + 12 {
                let node =
                    ResourceNode::starting(TileCoord::new(x, y), ResourceKind::Wood).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                trees.push(node);
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, if watched { TOWN } else { FAR });
    let mut ids = Vec::new();
    for n in 0..VILLAGERS {
        let at = TileCoord::new(TOWN.x + 4 + n % 4, TOWN.y - 6 + n / 4 * 4);
        let id = w
            .spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
        // The first column is the forest edge facing the Town Center.
        let tree = trees[n as usize];
        w.issue_gather(player, id, tree.id).unwrap();
        ids.push(id);
    }
    (w, ids)
}

/// Far from the camp: nobody watches it.
pub(super) const FAR: TileCoord = TileCoord::new(2_000, 2_000);

/// The person at seat 1 looks at `at`, at unit zoom.
pub(super) fn look(w: &mut GameWorld, at: TileCoord) {
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(at.x - 16, at.y - 16, 64, 36),
        unit_zoom: true,
    }]);
}

/// Wood banked and return routes asked for in `ticks` (`camp_world`). With
/// `research_every`, the player's researched technologies change that often
/// (ticks), as an AI's do in a late game.
fn camp(distance: i32, watched: bool, ticks: u32, research_every: u32) -> (u32, u64) {
    let (mut w, _) = camp_world(distance, watched);
    let player = PlayerId(0);
    let before = w.gather_work().return_routes;
    for tick in 0..ticks {
        if research_every > 0 && tick % research_every == 0 {
            // Loom changes nothing a woodcutter's trip is timed with.
            // `complete_research` wakes the player's gatherers the same way.
            w.economy.players.get_mut(&player).unwrap().researched ^= crate::Tech::Loom.bit();
            w.wake_player_gatherers(player);
        }
        w.advance();
    }
    let wood = w.player_economy(player).unwrap().stockpile.wood;
    (wood, w.gather_work().return_routes - before)
}

#[test]
fn an_unwatched_camp_banks_the_watched_wood_within_fifteen_percent() {
    for distance in [4, 8, 16] {
        let (watched, _) = camp(distance, true, 6_000, 0);
        let (unwatched, _) = camp(distance, false, 6_000, 0);
        assert!(
            watched > 0,
            "{distance} tiles: the watched camp banked nothing"
        );
        let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
        assert!(
            gap.abs() <= 0.15,
            "{distance} tiles: unwatched {unwatched} against watched {watched} ({:+.1}%)",
            gap * 100.0
        );
    }
}

#[test]
fn watching_a_cutter_on_the_way_home_keeps_its_load_without_banking_it() {
    for (available, research) in [(10, false), (10, true), (3, false), (1, true)] {
        interrupt_return(available, research);
    }
}

fn interrupt_return(available: u16, research: bool) {
    let (mut w, ids) = camp_world(16, false);
    let id = ids[0];
    w.advance();
    let saved = w.snapshot([0; 32]).unwrap();
    let record = saved.units.iter().find(|r| r.unit.id == id).unwrap();
    let (trip, short) = record.gather.trip().unwrap();
    assert_eq!(short, 0);
    let tree = trip.site.0;
    let before = w.resource_remaining(tree).unwrap();
    while w.tick.0 + 2 < trip.due {
        w.advance();
    }
    assert_eq!(w.resource_remaining(tree), Some(before));
    let bank = |w: &GameWorld| w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    let stock = bank(&w);
    if research {
        let player = PlayerId(0);
        w.economy.players.get_mut(&player).unwrap().researched ^= crate::Tech::Loom.bit();
        w.wake_player_gatherers(player);
    }
    let at_wake = if available < 10 {
        let Terrain::Map { generator, overlay } = &mut w.terrain else {
            unreachable!()
        };
        overlay
            .deplete(generator, tree, before - available)
            .unwrap();
        available
    } else {
        before
    };
    look(&mut w, TOWN);
    w.advance();
    assert_eq!(w.unit(id).unwrap().carried.unwrap().amount, available);
    let task = w.economy.gatherers.get(&id).unwrap();
    let piece = u64::from(w.config.tick_hz) * 1_000_000;
    assert_eq!(task.credits_at(w.tick.0) / piece, u64::from(10 - available));
    assert_eq!(w.resource_remaining(tree), Some(at_wake - available));
    assert_eq!(bank(&w), stock);
    w.advance();
    assert_eq!(w.resource_remaining(tree), Some(at_wake - available));
}
