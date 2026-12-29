use super::*;
struct RemoteIncome {
    w: GameWorld,
    local: EntityId,
    local_workers: Vec<EntityId>,
    remote: EntityId,
    remote_workers: Vec<EntityId>,
    deposits: u32,
    warmup_deposits: u32,
}

fn remote_wood(w: &GameWorld, local: TileCoord) -> ResourceNode {
    for y in 1..15 {
        for x in 1..15 {
            let origin = TileCoord::new(x * 16, y * 16);
            let Some(node) = w.nearest_resource(origin, ResourceKind::Wood, 10, None) else {
                continue;
            };
            let dx = i64::from(node.tile.x - local.x);
            let dy = i64::from(node.tile.y - local.y);
            if dx * dx + dy * dy > 190 * 190
                && node.tile.x < 225
                && node.tile.y < 225
                && w.nearest_resource(node.tile, ResourceKind::Wood, 10, Some(node.id))
                    .is_some()
            {
                return node;
            }
        }
    }
    panic!("fixture needs a separate wooded domain");
}

fn stalled_food(
    w: &mut GameWorld,
    remote: EntityId,
    town_center: EntityId,
    workers: &[EntityId],
) -> (u32, u32) {
    let anchor = w.building(town_center).unwrap().footprint.min;
    let town_centers: Vec<_> = w
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .filter(|b| b.id != town_center)
        .map(|b| b.footprint)
        .collect();
    let local_mill = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .next()
        .unwrap()
        .into_owned();
    reserves(w, 0, 30_000, 30_000, 30_000);
    w.issue_garrison(PlayerId(0), remote, town_center).unwrap();
    let earned = make_farmers(w, workers, anchor);
    assert!(
        earned >= 120,
        "stalled group must have old real deposits to expire"
    );
    w.issue_ungarrison(PlayerId(0), town_center, Some(remote))
        .unwrap();
    // Ordinary farm repair may have added more Mills during productive
    // warmup. Remove every food-accepting drop-off, including foundations.
    let dropoffs: Vec<_> = w
        .player_buildings(PlayerId(0))
        .filter(|b| b.kind.accepts(ResourceKind::Food))
        .map(|b| b.id)
        .collect();
    for id in dropoffs {
        w.remove_building(id);
    }
    assert!(
        w.nearest_dropoff(
            PlayerId(0),
            w.unit(workers[0]).unwrap().position.tile_floor(),
            ResourceKind::Food
        )
        .is_none()
    );
    let food = resource_stock(w, ResourceKind::Food);
    reserves(w, food, 0, 30_000, 30_000);
    // While neither domain manages them, the real farmers fill their loads
    // without a drop-off. Preserve their ordinary Food jobs before readoption.
    advance(w, 2_000);
    assert_eq!(resource_stock(w, ResourceKind::Food), food);
    assert!(
        workers
            .iter()
            .all(|id| w.unit(*id).unwrap().carried.is_some_and(|load| {
                load.kind == ResourceKind::Food && load.amount >= VILLAGE_RULES.villager_capacity
            })),
        "stalled farmers must retain full real food loads"
    );
    // Enclose the Town Center with one-tile towers. They block real drop-off
    // paths while leaving workers inside the Steward's strategic walking zone.
    // The unsealed local drop-offs remain outside that zone.
    let site = (12..50)
        .find_map(|radius| {
            [(radius, 0), (0, radius), (-radius, 0), (0, -radius)]
                .into_iter()
                .map(|(dx, dy)| TileCoord::new(anchor.x + dx, anchor.y + dy))
                .find(|at| {
                    (at.y - 2..=at.y + 5).all(|y| {
                        (at.x - 2..=at.x + 5).all(|x| {
                            w.validate_building_placement(
                                PlayerId(0),
                                BuildingKind::WatchTower,
                                TileCoord::new(x, y),
                            )
                            .is_ok()
                        })
                    }) && w
                        .query(aoe_core::TileRect::from_xywh(at.x - 2, at.y - 2, 8, 8))
                        .0
                        .is_empty()
                })
        })
        .expect("a clear plot for a physically isolated host");
    w.issue_move(remote, position(TileCoord::new(site.x - 1, site.y)))
        .unwrap();
    advance(w, 2_000);
    assert_eq!(resource_stock(w, ResourceKind::Food), food);
    let town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(site.x, site.y, 4, 4),
            true,
        )
        .unwrap();
    for y in site.y - 2..=site.y + 5 {
        for x in site.x - 2..=site.x + 5 {
            if x == site.x - 2 || x == site.x + 5 || y == site.y - 2 || y == site.y + 5 {
                w.insert_building(
                    PlayerId(0),
                    BuildingKind::WatchTower,
                    aoe_core::TileRect::from_xywh(x, y, 1, 1),
                    true,
                )
                .unwrap();
            }
        }
    }
    for rect in town_centers {
        w.insert_building(PlayerId(0), BuildingKind::TownCenter, rect, true)
            .unwrap();
    }
    w.issue_garrison(PlayerId(0), remote, town_center).unwrap();
    advance(w, 20);
    assert_eq!(
        assigned(w, remote, workers, ResourceKind::Food),
        workers.len()
    );
    w.validate_building_placement(PlayerId(0), BuildingKind::Mill, local_mill.footprint.min)
        .unwrap();
    w.insert_building(PlayerId(0), BuildingKind::Mill, local_mill.footprint, true)
        .unwrap();
    let rect = w.building(town_center).unwrap().footprint;
    let center = TileCoord::new(rect.min.x + 2, rect.min.y + 2);
    for dropoff in w
        .player_buildings(PlayerId(0))
        .filter(|b| b.kind.accepts(ResourceKind::Food) && b.id != town_center)
    {
        let dx = i64::from(dropoff.footprint.min.x - center.x);
        let dy = i64::from(dropoff.footprint.min.y - center.y);
        assert!(
            dx * dx + dy * dy > i64::from(crate::STEWARD_RULES.radius_tiles).pow(2),
            "restored local Mill must remain outside the managed remote domain"
        );
    }
    // The deposit history is 60 seconds long. Keep a managed full-load group
    // unproductive for longer, so that every old real deposit expires. The
    // farmers carry their loads towards the far Town Center meanwhile: much
    // later the first would cross the border of this Steward's land.
    let quiet_ticks = 75 * w.config().tick_hz;
    let mut deposits = 0;
    for _ in 0..quiet_ticks {
        w.advance();
        let next = resource_stock(w, ResourceKind::Food);
        deposits += next.saturating_sub(food);
        assert_eq!(next, food);
        // Every worker stays in the managed group. A farmer the Steward hands
        // a fresh job while every drop-off is sealed off is released from it
        // at once, as route answers are now instant (#978); none gathers
        // anything else.
        assert!(
            workers
                .iter()
                .all(|id| w.steward_controller(*id) == Some(remote)
                    && w.gathering_kind(*id)
                        .is_none_or(|kind| kind == ResourceKind::Food)),
            "{:?}",
            workers
                .iter()
                .map(|id| (
                    *id,
                    w.steward_controller(*id),
                    w.unit(*id).unwrap().position.tile_floor(),
                    w.gather_tile(*id),
                    w.unit(*id).unwrap().task,
                    w.unit(*id).unwrap().carried,
                    w.gathering_kind(*id)
                ))
                .collect::<Vec<_>>()
        );
        assert!(
            workers
                .iter()
                .all(|id| w.unit(*id).unwrap().carried.is_some_and(|load| {
                    load.kind == ResourceKind::Food
                        && load.amount >= VILLAGE_RULES.villager_capacity
                }))
        );
    }
    assert_eq!(deposits, 0);
    (deposits, earned)
}

fn remote_income_world(kind: ResourceKind, stalled: bool) -> RemoteIncome {
    assert!(!stalled || kind == ResourceKind::Food);
    let (mut w, local, local_workers, node) = roomy_wood_realm(20);
    // This fixture compares gross deposits and stock-neutral transactions.
    let scout = w.units().find(|u| u.kind == UnitKind::Scout).unwrap().id;
    w.kill_unit(w.lookup[&scout]);
    w.remove_unit(scout);
    let local_town_center = w.steward_town_center(local).unwrap();
    let local_rect = w.building(local_town_center).unwrap().footprint;
    w.issue_ungarrison(PlayerId(0), local_town_center, Some(local))
        .unwrap();
    let source = remote_wood(&w, node.tile);
    let town_center = place_near(
        &mut w,
        BuildingKind::TownCenter,
        TileCoord::new(source.tile.x + 14, source.tile.y + 14),
    );
    let footprint = w.building(town_center).unwrap().footprint;
    let exit = (footprint.min.y - 1..=footprint.max.y)
        .flat_map(|y| (footprint.min.x - 1..=footprint.max.x).map(move |x| TileCoord::new(x, y)))
        .find(|tile| w.tile_free(*tile))
        .unwrap();
    let remote = w
        .spawn_kind(PlayerId(0), UnitKind::Steward, position(exit))
        .unwrap();

    // Complete drop-offs before residents exist, so their chosen initial work
    // tiles cannot end up inside a newly inserted Camp or Mill footprint.
    let dropoff = if kind == ResourceKind::Food {
        place_near(&mut w, BuildingKind::Mill, footprint.min)
    } else {
        place_near(&mut w, BuildingKind::LumberCamp, source.tile)
    };
    // Twelve 5x5 farms fit inside the Steward's zone; twenty do not.
    let remote_workers = workers_near(&mut w, source.tile, 12);
    assert!(
        remote_workers.iter().all(|id| {
            !w.building(dropoff)
                .unwrap()
                .footprint
                .contains(w.unit(*id).unwrap().position.tile_floor())
        }),
        "remote workers must start outside the completed drop-off"
    );
    assert!(w.steward_status(remote).is_none());
    let (deposits, warmup_deposits) = if stalled {
        stalled_food(&mut w, remote, town_center, &remote_workers)
    } else {
        let deposits = if kind == ResourceKind::Food {
            reserves(&mut w, 0, 30_000, 30_000, 30_000);
            w.issue_garrison(PlayerId(0), remote, town_center).unwrap();
            make_farmers(&mut w, &remote_workers, footprint.min)
        } else {
            reserves(&mut w, 30_000, 0, 30_000, 30_000);
            let mut setup_ticks = 0;
            for worker in &remote_workers {
                let mut admitted = false;
                let mut attempted = 0;
                for _ in 0..8 {
                    // Replenish ordinary shared path work between attempts.
                    w.advance();
                    setup_ticks += 1;
                    let from = w.unit(*worker).unwrap().position.tile_floor();
                    let mut tried = BTreeSet::new();
                    for _ in 0..64 {
                        let Some(node) = w.nearest_resource_matching(from, kind, 10, None, |n| {
                            !tried.contains(&n.id)
                        }) else {
                            break;
                        };
                        tried.insert(node.id);
                        attempted += 1;
                        if w.issue_gather(PlayerId(0), *worker, node.id).is_ok() {
                            admitted = true;
                            break;
                        }
                    }
                    if admitted {
                        break;
                    }
                }
                assert!(
                    admitted,
                    "remote worker {worker:?} needs a reachable ordinary {kind:?} job; tried {attempted}"
                );
            }
            assert!(
                w.steward_status(remote).is_none(),
                "ordinary Wood setup precedes management"
            );
            w.issue_garrison(PlayerId(0), remote, town_center).unwrap();
            advance(&mut w, 3_000 - setup_ticks);
            observed_deposits(&mut w, 1_000, kind)
        };
        assert!(
            deposits >= 120,
            "remote {kind:?} group must actually deposit during the last50seconds: {deposits}"
        );
        (deposits, deposits)
    };
    assert!(assigned(&w, remote, &remote_workers, kind) >= 11);
    let local_town_center = w
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .find(|b| b.footprint == local_rect)
        .unwrap()
        .id;
    w.issue_garrison(PlayerId(0), local, local_town_center)
        .unwrap();
    // Seat the Prefect without a management turn on the warmup reserves.
    // A site retains its cadence when it is vacant.
    w.advance_garrisons(&mut Vec::new());
    assert!(w.steward_status(local).is_some());
    // Identical current stocks in every comparison, balanced to the existing
    // 45:30 Food:Wood mix. This does not fabricate production/deposit events.
    // Warmup peaks differ. Hold identical amounts in the same 45:30 ratio
    // so the only difference between the two decisions is recent income.
    reserves(&mut w, 150, 100, 3_000, 3_000);
    w.issue_manager_reserve(PlayerId(0), None).unwrap();
    reserves(&mut w, 1_500, 1_000, 30_000, 30_000);
    assert_eq!(
        w.player_economy(PlayerId(0)).unwrap().manager_funds(),
        [1350, 900, 27000, 27000]
    );
    RemoteIncome {
        w,
        local,
        local_workers,
        remote,
        remote_workers,
        deposits,
        warmup_deposits,
    }
}

fn first_local_pass(group: &mut RemoteIncome) {
    let w = &mut group.w;
    let town = w.steward_town_center(group.local).unwrap();
    let office = crate::OfficeId::new(town, crate::OfficeRank::Prefect);
    for _ in 0..w.config().ticks(crate::STEWARD_RULES.period_ticks) {
        // A remote phase can spend reserves before the local Prefect acts.
        // Keep equal starting reserves and preserve actual delivery history.
        reserves(w, 1_500, 1_000, 30_000, 30_000);
        w.advance();
        if w.office(office)
            .and_then(|office| office.last_report.as_ref())
            .is_some_and(|report| report.tick == w.tick.0)
        {
            return;
        }
    }
    panic!("the local Prefect must receive a manager pass");
}

fn food_jobs(group: &RemoteIncome) -> usize {
    group
        .local_workers
        .iter()
        .filter(|id| {
            group.w.gathering_kind(**id) == Some(ResourceKind::Food)
                || group
                    .w
                    .economy
                    .builders
                    .get(id)
                    .and_then(|job| group.w.building(job.building))
                    .is_some_and(|b| b.kind == BuildingKind::Farm)
        })
        .count()
}

#[test]
fn stalled_remote_food_jobs_do_not_count_as_income_without_deposits() {
    let mut productive = remote_income_world(ResourceKind::Food, false);
    let mut stalled = remote_income_world(ResourceKind::Food, true);
    assert!(productive.deposits >= 120);
    assert!(
        stalled.warmup_deposits >= 120,
        "test real history expiry, not a never-productive group"
    );
    assert_eq!(stalled.deposits, 0);
    assert_eq!(
        assigned(
            &productive.w,
            productive.remote,
            &productive.remote_workers,
            ResourceKind::Food
        ),
        12
    );
    // All 12 stay managed; one sealed-off farmer was released from its job
    // (see `stalled_food`).
    assert_eq!(
        stalled
            .remote_workers
            .iter()
            .filter(|id| stalled.w.steward_controller(**id) == Some(stalled.remote))
            .count(),
        12
    );
    assert_eq!(
        productive.w.player_economy(PlayerId(0)).unwrap().stockpile,
        stalled.w.player_economy(PlayerId(0)).unwrap().stockpile
    );
    first_local_pass(&mut productive);
    first_local_pass(&mut stalled);
    let recent =
        stalled.w.economy.income[&PlayerId(0)].recent(stalled.w.tick.0, stalled.w.config().tick_hz);
    assert_eq!(recent[ResourceKind::Food as usize], 0);
    assert_eq!(
        resource_stock(&stalled.w, ResourceKind::Food),
        1_500,
        "the still-stalled group must not deposit before the inspected decision"
    );
    let productive_wood = assigned(
        &productive.w,
        productive.local,
        &productive.local_workers,
        ResourceKind::Wood,
    );
    let stalled_wood = assigned(
        &stalled.w,
        stalled.local,
        &stalled.local_workers,
        ResourceKind::Wood,
    );
    assert!(
        productive_wood > stalled_wood,
        "equal Food job counts must not imply equal income: Wood {productive_wood} with deposits, {stalled_wood} without"
    );
    assert!(
        food_jobs(&stalled) > food_jobs(&productive),
        "zero actual Food income leaves local Food demand"
    );
}
