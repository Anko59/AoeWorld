use super::*;
use crate::AnimalKind;
use aoe_map::{ResourceKind, ResourceNode};

mod forest;
mod regrowth;
mod training;

fn advance(w: &mut GameWorld, seconds: u32) {
    for _ in 0..seconds * w.config().tick_hz {
        w.advance();
    }
}

fn recover_after(w: &mut GameWorld, seconds: u64) {
    w.tick.0 += seconds * u64::from(w.config().tick_hz);
    w.advance_resource_recovery(&mut |_| true);
}

fn tree_line() -> (GameWorld, [ResourceNode; 3]) {
    let (mut w, _) = super::snapshot_roundtrip::flat();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    for y in 10..100 {
        for x in 10..100 {
            let tiles = [0, 1, 2, 3].map(|dx| TileCoord::new(x + dx, y));
            // Also keep the open side and the perimeter away from natural woods.
            if !(y - 1..=y + 1).all(|ny| {
                (x - 1..=x + 3).all(|nx| {
                    generator
                        .tile_and_node_with_cancel(TileCoord::new(nx, ny), &|| false)
                        .unwrap()
                        .is_some_and(|(ground, node)| ground.passable && node.is_none())
                })
            }) {
                continue;
            }
            let trees = [tiles[0], tiles[1], tiles[2]]
                .map(|tile| ResourceNode::starting(tile, ResourceKind::Wood).unwrap());
            for tree in trees {
                overlay.insert_starting_resource(generator, tree).unwrap();
            }
            return (w, trees);
        }
    }
    panic!("fixture needs a clear forest edge");
}

#[test]
fn occupied_ground_defers_regrowth_and_pending_growth_survives_a_save() {
    let (mut w, [_, edge, _]) = tree_line();
    w.deplete_resource(edge.id, edge.initial_amount).unwrap();
    let at = WorldPosition::from_tile_center(edge.tile).unwrap();
    let villager = w.spawn_villager(PlayerId(0), at).unwrap();
    recover_after(&mut w, 899);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = super::snapshot_roundtrip::flat().0;
    restored.set_tick_hz(10);
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    recover_after(&mut restored, 1);
    assert_eq!(restored.resource_remaining(edge.id), Some(0));
    restored.kill_unit(restored.lookup[&villager]);
    advance(&mut restored, 120);
    assert_eq!(restored.resource_remaining(edge.id), Some(10));
}

fn herd(w: &mut GameWorld, x: i32) -> [EntityId; 2] {
    let members = [x, x + 1].map(|x| {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
        w.spawn_animal(AnimalKind::Deer, at).unwrap()
    });
    w.register_herd(&members);
    members
}

#[test]
fn a_herd_recovers_near_its_own_survivor_and_an_extinct_herd_stays_gone() {
    let mut w = world();
    let [first, survivor] = herd(&mut w, 100);
    let extinct = herd(&mut w, 104);
    for id in [first, extinct[0], extinct[1]] {
        assert!(w.strike_animal(id, EntityId(u32::MAX), u16::MAX));
    }
    advance(&mut w, 239);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut w = world();
    w.restore_snapshot(&snapshot, [0; 32], &|| false).unwrap();
    assert_eq!(w.animals().filter(|a| a.hp > 0).count(), 1);
    advance(&mut w, 1);
    let born = w.animals().find(|a| a.hp > 0 && a.id != survivor).unwrap();
    let position = born.position.tile_floor();
    assert_eq!(born.kind, AnimalKind::Deer);
    assert_ne!(position, TileCoord::new(101, 100));
    assert!(position.x.abs_diff(101).max(position.y.abs_diff(100)) <= 2);
    advance(&mut w, 480);
    assert_eq!(w.animals().filter(|a| a.hp > 0).count(), 2);
}

#[test]
fn a_tree_waits_while_a_unit_overlaps_from_the_adjacent_tile() {
    let (mut world, [_, edge, _]) = tree_line();
    world
        .deplete_resource(edge.id, edge.initial_amount)
        .unwrap();
    let center = WorldPosition::from_tile_center(edge.tile).unwrap();
    let at = WorldPosition::new(center.x, center.y + 520);
    assert_ne!(at.tile_floor(), edge.tile);
    let unit = world.spawn_villager(PlayerId(0), at).unwrap();
    recover_after(&mut world, 900);
    let unit = world.unit(unit).unwrap();
    assert!(world.body_position_clear(unit.kind, unit.position));
    assert_eq!(world.resource_remaining(edge.id), Some(0));
}

#[test]
fn a_mixed_flock_breeds_back_each_species_it_lost() {
    use AnimalKind::{ChickenA, CowA, Sheep};
    let mut w = world();
    let flock = [CowA, ChickenA, ChickenA, Sheep]
        .into_iter()
        .zip(100..)
        .map(|(kind, x)| {
            let at = WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
            w.spawn_animal(kind, at).unwrap()
        })
        .collect::<Vec<_>>();
    w.register_herd(&flock);
    for &id in [&flock[0], &flock[3]] {
        assert!(w.strike_animal(id, EntityId(u32::MAX), u16::MAX));
    }
    let living = |w: &GameWorld| {
        let mut kinds: Vec<_> = w.animals().filter(|a| a.hp > 0).map(|a| a.kind).collect();
        kinds.sort_unstable();
        kinds
    };
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut w = world();
    w.restore_snapshot(&snapshot, [0; 32], &|| false).unwrap();
    // The sheep comes first: 100 food take 300 s, then the cow's 150 take 450.
    advance(&mut w, 299);
    assert_eq!(living(&w).len(), 2);
    advance(&mut w, 2);
    assert_eq!(living(&w), [Sheep, ChickenA, ChickenA]);
    advance(&mut w, 451);
    let mut start = vec![CowA, ChickenA, ChickenA, Sheep];
    start.sort_unstable();
    assert_eq!(living(&w), start);
}

#[test]
fn a_later_heavier_loss_waits_its_own_time() {
    use AnimalKind::{ChickenA, CowA, Sheep};
    let mut w = world();
    let flock = [CowA, ChickenA, ChickenA, Sheep]
        .into_iter()
        .zip(100..)
        .map(|(kind, x)| {
            let at = WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
            w.spawn_animal(kind, at).unwrap()
        })
        .collect::<Vec<_>>();
    w.register_herd(&flock);
    // The hen's 225 s were running when the cow died: the cow takes its 450.
    for &id in [&flock[1], &flock[0]] {
        assert!(w.strike_animal(id, EntityId(u32::MAX), u16::MAX));
    }
    let living = |w: &GameWorld| w.animals().filter(|a| a.hp > 0).count();
    advance(&mut w, 449);
    assert_eq!(living(&w), 2);
    advance(&mut w, 2);
    assert_eq!(living(&w), 3);
    advance(&mut w, 225);
    assert_eq!(living(&w), 4);
}

#[test]
fn a_grazer_without_meat_does_not_bring_hunted_game_back() {
    use AnimalKind::{Deer, Monkey};
    let mut w = world();
    let herd = [Deer, Deer, Monkey]
        .into_iter()
        .zip(100..)
        .map(|(kind, x)| {
            let at = WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
            w.spawn_animal(kind, at).unwrap()
        })
        .collect::<Vec<_>>();
    w.register_herd(&herd);
    for &deer in &herd[..2] {
        assert!(w.strike_animal(deer, EntityId(u32::MAX), u16::MAX));
    }
    advance(&mut w, 600);
    let living: Vec<_> = w.animals().filter(|a| a.hp > 0).map(|a| a.kind).collect();
    assert_eq!(living, [Monkey]);
}
