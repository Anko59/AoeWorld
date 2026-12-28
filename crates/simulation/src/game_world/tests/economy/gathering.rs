use super::*;

#[test]
fn a_full_load_returns_deposits_and_resumes_the_same_node() {
    let (mut world, node, id) = resource_world(ResourceKind::Wood);
    world.initialize_village(PlayerId(0), node.tile).unwrap();
    let before = world.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    world.issue_gather(PlayerId(0), id, node.id).unwrap();
    let mut returning = false;
    let mut deposited = false;
    for _ in 0..6000 {
        world.advance();
        let unit = world.unit(id).unwrap();
        assert!(unit.carried.is_none_or(|load| load.amount <= 10));
        returning |= unit.task == UnitTask::Returning;
        if world.player_economy(PlayerId(0)).unwrap().stockpile.wood == before + 10 {
            deposited = true;
            assert_eq!(world.gather_target(id), Some(node.id));
            break;
        }
    }
    assert!(returning && deposited);
    advance(&mut world, 2000);
    assert!(world.resource_remaining(node.id).unwrap() < node.initial_amount - 10);
}

#[test]
fn workers_stand_against_the_bush_or_tree_they_gather() {
    for kind in [ResourceKind::Food, ResourceKind::Wood] {
        let (mut world, node, id) = resource_world(kind);
        world.initialize_village(PlayerId(0), node.tile).unwrap();
        world.issue_gather(PlayerId(0), id, node.id).unwrap();
        let mut worked = false;
        for _ in 0..2000 {
            world.advance();
            let unit = world.unit(id).unwrap();
            if unit.task != UnitTask::Gathering {
                continue;
            }
            assert!(
                world.at_work_position(id, node.tile),
                "{kind:?}: {:?}",
                unit.position
            );
            assert_eq!(
                unit.position
                    .tile_floor()
                    .x
                    .abs_diff(node.tile.x)
                    .max(unit.position.tile_floor().y.abs_diff(node.tile.y)),
                1
            );
            worked = true;
            break;
        }
        assert!(worked, "{kind:?} gatherer never worked");
    }
}

#[test]
fn a_failed_resource_sink_never_depletes_or_creates_carried_resources() {
    let (mut world, node, id) = resource_world(ResourceKind::Wood);
    world.issue_gather(PlayerId(0), id, node.id).unwrap();
    for _ in 0..200 {
        world.advance_with_resource_sink(&mut |_| false);
    }
    assert_eq!(
        world.resource_remaining(node.id).unwrap(),
        node.initial_amount
    );
    assert_eq!(world.unit(id).unwrap().carried, None);
    // Start a fresh work-only interval after exercising the rejected sink.
    world.issue_stop(PlayerId(0), id).unwrap();
    world.issue_gather(PlayerId(0), id, node.id).unwrap();
    place_at_work(&mut world, id);
    advance(&mut world, 200);
    assert_eq!(world.unit(id).unwrap().carried.unwrap().amount, 3);
}

#[test]
fn all_four_loads_deposit_into_only_the_matching_player_stockpile_field() {
    fn amount(stockpile: crate::Stockpile, kind: ResourceKind) -> u32 {
        match kind {
            ResourceKind::Food => stockpile.food,
            ResourceKind::Wood => stockpile.wood,
            ResourceKind::Gold => stockpile.gold,
            ResourceKind::Stone => stockpile.stone,
        }
    }
    for kind in [
        ResourceKind::Food,
        ResourceKind::Wood,
        ResourceKind::Gold,
        ResourceKind::Stone,
    ] {
        let (mut world, node, id) = resource_world(kind);
        let scout = world.initialize_village(PlayerId(0), node.tile).unwrap();
        // Only deposits should change the stockpile during the walk.
        world.kill_unit(world.lookup[&scout]);
        let before = world.player_economy(PlayerId(0)).unwrap().stockpile;
        world.issue_gather(PlayerId(0), id, node.id).unwrap();
        for _ in 0..4000 {
            world.advance();
            if amount(world.player_economy(PlayerId(0)).unwrap().stockpile, kind)
                != amount(before, kind)
            {
                break;
            }
        }
        let after = world.player_economy(PlayerId(0)).unwrap().stockpile;
        assert_eq!(amount(after, kind), amount(before, kind) + 10);
        for other in [
            ResourceKind::Food,
            ResourceKind::Wood,
            ResourceKind::Gold,
            ResourceKind::Stone,
        ] {
            if other != kind {
                assert_eq!(amount(after, other), amount(before, other));
            }
        }
        assert_eq!(world.unit(id).unwrap().carried, None);
    }
}

#[test]
fn authoritative_job_kind_survives_collection_and_return_but_clears_on_stop() {
    let (mut world, node, id) = resource_world(ResourceKind::Wood);
    world.initialize_village(PlayerId(0), node.tile).unwrap();
    world.issue_gather(PlayerId(0), id, node.id).unwrap();
    assert_eq!(world.gathering_kind(id), Some(ResourceKind::Wood));
    assert!(world.unit(id).unwrap().carried.is_none());
    for _ in 0..6000 {
        world.advance();
        assert_eq!(world.gathering_kind(id), Some(ResourceKind::Wood));
        if world.unit(id).unwrap().task == UnitTask::Returning {
            break;
        }
    }
    let unit = world.unit(id).unwrap();
    assert_eq!(unit.task, UnitTask::Returning);
    assert!(unit.carried.is_some());
    world.issue_move(id, unit.position).unwrap();
    assert_eq!(world.gathering_kind(id), None);
    // A worker stepped up against its node walks the last step to the centre.
    for _ in 0..40 {
        world.advance();
    }
    assert_eq!(world.unit(id).unwrap().task, UnitTask::Carrying);
    assert!(world.unit(id).unwrap().carried.is_some());
}

/// Finds a fixture node of `kind` that has a passable neighbour tile.
fn accessible_node(
    generator: &aoe_map::MapChunkGenerator,
    world: &GameWorld,
    kind: ResourceKind,
) -> ResourceNode {
    for y in 0..8 {
        for x in 0..8 {
            for node in generator.chunk(x, y).unwrap().resources {
                if node.kind != kind {
                    continue;
                }
                let reachable = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        (dx != 0 || dy != 0)
                            && world.terrain().passable(
                                TileCoord::new(node.tile.x + dx, node.tile.y + dy),
                                world.config(),
                            )
                    })
                });
                if reachable {
                    return node;
                }
            }
        }
    }
    panic!("fixture needs an accessible {kind:?} node");
}

/// A villager spawned on a passable tile next to `node`.
fn gatherer_at(world: &mut GameWorld, node: ResourceNode) -> EntityId {
    let tile = (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .find(|(dx, dy)| {
            (*dx != 0 || *dy != 0)
                && world.terrain().passable(
                    TileCoord::new(node.tile.x + dx, node.tile.y + dy),
                    world.config(),
                )
        })
        .map(|(dx, dy)| TileCoord::new(node.tile.x + dx, node.tile.y + dy))
        .expect("node has a passable neighbour");
    world
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
        .expect("villager spawn")
}

mod crowd;
mod emptied_tree;
mod jobs;
mod office_mode;
mod office_reach;
mod office_walk;
mod replay;
mod sheltered;
mod unwatched;

fn place_at_work(world: &mut GameWorld, id: EntityId) {
    let to = world.economy.gatherers[&id].work_position.unwrap();
    let index = world.lookup[&id];
    let from = world.units[index].state.position;
    world.units[index].state.position = to;
    let state = world.units[index].state;
    world.track_unit_step(id, from.tile_floor(), &state);
    world.stop_movement(index);
}

#[test]
fn the_last_berries_lead_only_to_nearby_berries_or_idle() {
    use crate::game_world::tests::far_orders::wide_world;

    for another in [false, true] {
        let mut w = wide_world();
        let player = PlayerId(0);
        w.set_human_seats(&[player]);
        w.set_fog_disabled(true);
        w.set_unwatched_trips(false);
        w.place_town_center(player, office_mode::TOWN).unwrap();
        let berries = ResourceNode::starting(TileCoord::new(209, 200), ResourceKind::Food).unwrap();
        let next = ResourceNode::starting(TileCoord::new(212, 200), ResourceKind::Food).unwrap();
        let tree = ResourceNode::starting(TileCoord::new(209, 202), ResourceKind::Wood).unwrap();
        if let Terrain::Map { generator, overlay } = &mut w.terrain {
            for node in [berries, tree, next] {
                if node.id != next.id || another {
                    overlay.insert_starting_resource(generator, node).unwrap();
                }
            }
            overlay
                .deplete(generator, berries.id, berries.initial_amount - 1)
                .unwrap();
        }
        let site = w
            .insert_building(
                player,
                BuildingKind::House,
                aoe_core::TileRect::from_xywh(207, 205, 2, 2),
                false,
            )
            .unwrap();
        w.prepare_navigation(&|| false).unwrap();
        let id = w
            .spawn_villager(
                player,
                WorldPosition::from_tile_center(TileCoord::new(206, 200)).unwrap(),
            )
            .unwrap();
        let before = w.player_economy(player).unwrap().stockpile.food;
        w.issue_gather(player, id, berries.id).unwrap();
        for _ in 0..2000 {
            w.advance();
            assert!(!w.economy.builders.contains_key(&id));
            if w.player_economy(player).unwrap().stockpile.food > before {
                break;
            }
        }
        assert_eq!(w.player_economy(player).unwrap().stockpile.food, before + 1);
        advance(&mut w, 100);
        assert_eq!(w.gather_target(id), another.then_some(next.id));
        assert_eq!(w.economy.builders.assigned_count(site), 0);
        if !another {
            let unit = w.unit(id).unwrap();
            assert_eq!(unit.task, UnitTask::Idle);
            assert_eq!(w.worker_activity(&unit), UnitTask::Idle);
            assert!(w.is_stray_idle(&unit));
            advance(&mut w, 200);
            assert_eq!(w.unit(id).unwrap().position, unit.position);
        }
    }
}
