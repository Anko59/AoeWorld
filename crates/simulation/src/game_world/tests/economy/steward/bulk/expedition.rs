use super::*;

#[test]
fn an_unwatched_town_finds_work_past_its_depleted_ring_and_pays_for_travel() {
    fn run(watched: bool, food: u32, start: i32) -> (u64, u64) {
        let (package, pages, water) = fixture::flat_fixture(false);
        let generator = package
            .generator_with_environment(pages.clone(), water.clone(), Vec::new(), Vec::new())
            .unwrap();
        let mut w =
            GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
        let seat = PlayerId(0);
        // No natural resources left inside the town. Only three starting
        // trees, all outside both a worker's search and the adjacent ring.
        for y in 0..8 {
            for x in 0..8 {
                for node in generator.chunk(x, y).unwrap().resources {
                    w.deplete_resource(node.id, node.initial_amount).unwrap();
                }
            }
        }
        let distant = start > 224;
        let miners = distant && food > 0;
        let ore = (134..145)
            .map(|x| TileCoord::new(x, 128))
            .find(|&t| {
                generator.object_at(t).is_none() && generator.tile_at(t).is_some_and(|p| p.passable)
            })
            .map(|t| aoe_map::ResourceNode::starting(t, ResourceKind::Gold).unwrap())
            .unwrap();
        let trees: Vec<_> = (start..start + 11)
            .flat_map(|x| (124..137).map(move |y| TileCoord::new(x, y)))
            .filter(|&t| {
                generator.object_at(t).is_none() && generator.tile_at(t).is_some_and(|p| p.passable)
            })
            .step_by(4)
            .take(3)
            .map(|tile| aoe_map::ResourceNode::starting(tile, ResourceKind::Wood).unwrap())
            .collect();
        assert_eq!(trees.len(), 3);
        if let Terrain::Map { generator, overlay } = &mut w.terrain {
            if miners {
                overlay.insert_starting_resource(generator, ore).unwrap();
            }
            for node in &trees {
                overlay.insert_starting_resource(generator, *node).unwrap();
            }
        }
        w.resource_chunks.get_mut().unwrap().clear();
        w.resource_collision_changed();
        let tc = w
            .insert_building(
                seat,
                BuildingKind::TownCenter,
                aoe_core::TileRect::from_xywh(122, 126, 4, 4),
                true,
            )
            .unwrap();
        let p = w.economy.players.get_mut(&seat).unwrap();
        p.age = if distant { Age::Feudal } else { Age::Castle };
        p.stockpile = Stockpile {
            food,
            wood: 0,
            stone: 10000,
            gold: 10000,
        };
        let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
        let workers: Vec<_> = (126..130)
            .map(|y| w.spawn_villager(seat, at(130, y)).unwrap())
            .collect();
        let steward = w.spawn_kind(seat, UnitKind::Steward, at(121, 126)).unwrap();
        w.set_human_seats(&[PlayerId(1)]);
        w.set_diplomacy_ai_seats(&[seat]);
        if watched {
            w.set_human_views(&[HumanView {
                player: PlayerId(1),
                region: aoe_core::TileRect::from_xywh(115, 110, 60, 44),
                unit_zoom: true,
            }]);
        }
        if miners {
            for &id in &workers {
                w.issue_gather(seat, id, ore.id).unwrap();
            }
        }
        w.issue_garrison(seat, steward, tc).unwrap();
        w.advance_garrisons(&mut Vec::new());
        let wait = if distant {
            300 * w.config().tick_hz
        } else {
            2 * STEWARD_RULES_PERIOD
        };
        for _ in 0..wait {
            w.advance();
            if w.route_metrics.tree_hires > 0 {
                break;
            }
        }
        if !watched {
            assert!(
                w.route_metrics.tree_hires >= 2,
                "hired {} surveys {} refusals {} {:?}",
                w.route_metrics.tree_hires,
                w.route_metrics.wood_surveys,
                w.route_metrics.tree_refusals,
                w.steward_status(steward)
            );
            assert_eq!(w.player_economy(seat).unwrap().stockpile.wood, 0);
            let employed = workers
                .iter()
                .filter(|&&id| {
                    w.gather_tile(id)
                        .is_some_and(|t| trees.iter().any(|tree| tree.tile == t))
                        && w.steward_controller(id) == Some(steward)
                })
                .count();
            assert_eq!(employed as u64, w.route_metrics.tree_hires);
            assert!(
                trees
                    .iter()
                    .all(|n| w.resource_remaining(n.id) == Some(n.initial_amount))
            );
        }
        if distant {
            for _ in 0..600 * w.config().tick_hz {
                w.advance();
                if w.route_metrics.woodlot_paid > 0 {
                    break;
                }
            }
            assert!(w.route_metrics.woodlot_paid > 0);
            assert!(
                trees
                    .iter()
                    .any(|n| w.resource_remaining(n.id) != Some(n.initial_amount))
            );
        }
        (w.route_metrics.wood_surveys, w.route_metrics.tree_hires)
    }
    assert_eq!(run(true, 10000, 146), (0, 0));
    assert_eq!(run(false, 10000, 146).0, 1);
    assert_eq!(run(false, 0, 146).0, 1);
    assert!(run(false, 0, 232).1 >= 2);
    assert!(run(false, 10000, 232).1 >= 2);
}

// Check the published record separately from the synthetic hiring test above.
// These are historical observations, not thresholds for future game changes.
#[test]
fn world3_seed_one_report_records_recovery_and_both_controls() {
    let report = include_str!("../../../../../../../../docs/ai-scaling.md");
    for row in [
        "| Wood-poor seats past Feudal with military | 0/5 | 5/5 |",
        "| Wooded seats, combined military at minute 75 | 4,695 | 4,511 |",
        "| Callgrind instructions per tick | 7,033,787 | 6,825,655 |",
    ] {
        assert!(report.lines().any(|line| line == row), "{row}");
    }
}

#[test]
fn island_timber_survey_is_bounded_for_the_whole_crew() {
    use crate::game_world::tests::economy::bridges::river_fixture::river_sized;
    let mut w = river_sized(true, 4..8, 100, None, 61_440);
    let seat = PlayerId(0);
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for y in 0..32 {
            for x in 0..4 {
                for n in generator.chunk_resource_nodes((x, y)).unwrap() {
                    overlay.deplete(generator, n.id, n.initial_amount).unwrap();
                }
            }
        }
        for y in 480..544 {
            let tile = TileCoord::new(150, y);
            if generator.object_at(tile).is_none() {
                let tree = aoe_map::ResourceNode::starting(tile, ResourceKind::Wood).unwrap();
                overlay.insert_starting_resource(generator, tree).unwrap();
            }
        }
    }
    w.resource_collision_changed();
    let tc = w
        .insert_building(
            seat,
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(26, 510, 4, 4),
            true,
        )
        .unwrap();
    let p = w.economy.players.get_mut(&seat).unwrap();
    p.age = Age::Feudal;
    p.stockpile = Stockpile {
        food: 0,
        wood: 0,
        stone: 10000,
        gold: 10000,
    };
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    for y in 510..518 {
        w.spawn_villager(seat, at(34, y)).unwrap();
    }
    let steward = w.spawn_kind(seat, UnitKind::Steward, at(25, 510)).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_diplomacy_ai_seats(&[seat]);
    w.issue_garrison(seat, steward, tc).unwrap();
    w.advance_garrisons(&mut Vec::new());
    for _ in 0..300 * w.config().tick_hz {
        w.advance();
        let work = w.steward_work();
        assert!(
            work.timber_chunks <= 8 && work.timber_checks <= 4,
            "{work:?}"
        );
        if work.timber_checks > 0 {
            assert_eq!(w.route_metrics.tree_hires, 0);
            return;
        }
    }
    panic!("survey never reached overseas trees");
}
