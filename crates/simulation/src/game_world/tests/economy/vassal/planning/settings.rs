use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn vassal_settings_are_validated_owned_and_saved() {
    let (mut w, vassal, _) = setup();
    let owner = PlayerId(0);
    let settings = crate::VassalSettings::new(23, 84, 71);
    assert_eq!(
        w.issue_vassal_settings(PlayerId(1), vassal, settings),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_vassal_settings(owner, vassal, crate::VassalSettings::new(23, 101, 71)),
        Err(EconomyError::InvalidVassalSettings)
    );
    assert_eq!(
        w.vassal_status(vassal).unwrap().settings,
        crate::VassalSettings::default()
    );
    w.issue_vassal_settings(owner, vassal, settings).unwrap();
    let (restored, _) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(restored.vassal_status(vassal).unwrap().settings, settings);
}

#[test]
fn vassal_fortification_strength_increases_towers_wall_coverage_and_gates() {
    let (mut w, vassal, _) = setup();
    w.set_fog_disabled(true);
    let mut previous = [0; 4];
    for strength in [20, 35, 50, 75, 100] {
        w.issue_vassal_settings(
            PlayerId(0),
            vassal,
            crate::VassalSettings::new(strength, 50, 50),
        )
        .unwrap();
        let mut amounts = [0; 4];
        for (kind, footprint) in w.vassal_fortification(vassal) {
            amounts[0] += usize::from(kind.is_tower());
            amounts[1] += usize::from(kind.is_wall());
            amounts[2] += usize::from(kind.is_gate());
            if kind.is_barrier() {
                amounts[3] = amounts[3].max(
                    footprint
                        .min
                        .x
                        .abs_diff(92)
                        .max(footprint.min.y.abs_diff(92)) as usize,
                );
            }
        }
        assert!(
            amounts
                .iter()
                .zip(previous)
                .all(|(current, old)| *current >= old),
            "{strength}% produced {amounts:?} after {previous:?}"
        );
        assert!(amounts[1] > previous[1] && amounts[3] > previous[3]);
        previous = amounts;
    }
    assert!(previous[0] > 3 && previous[2] > 12);
}

#[test]
fn vassal_road_density_adds_trunk_routes_and_building_frontage() {
    let (mut w, vassal, _) = setup();
    w.set_fog_disabled(true);
    let mut previous = BTreeSet::new();
    for density in [0, 20, 35, 50, 75, 100] {
        w.issue_vassal_settings(
            PlayerId(0),
            vassal,
            crate::VassalSettings::new(50, density, 50),
        )
        .unwrap();
        let tiles: BTreeSet<_> = w
            .vassal_network(vassal)
            .into_iter()
            .filter(|(kind, _, _)| *kind == BuildingKind::Road)
            .map(|(_, tile, _)| tile)
            .collect();
        assert!(
            tiles.is_superset(&previous),
            "{density}% dropped earlier roads"
        );
        if density == 0 {
            assert!(tiles.is_empty());
        } else {
            assert!(
                tiles.len() > previous.len(),
                "{density}% still has {} tiles",
                tiles.len()
            );
        }
        if density > 50 {
            let work_sites: Vec<_> = w
                .vassal_fortification(vassal)
                .into_iter()
                .filter(|(kind, _)| {
                    matches!(
                        kind,
                        BuildingKind::Barracks | BuildingKind::ArcheryRange | BuildingKind::Stable
                    )
                })
                .map(|(_, rect)| rect)
                .chain(
                    w.player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
                        .map(|building| building.footprint),
                )
                .collect();
            assert!(tiles.difference(&previous).all(|&tile| {
                work_sites
                    .iter()
                    .any(|&rect| crate::game_world::economy::placement::adjacent(rect, tile))
            }));
        }
        previous = tiles;
    }
}

#[test]
fn vassal_building_speed_increases_shared_crews_and_foundation_starts() {
    let mut previous = (0, 0, 0);
    for speed in [0, 25, 50, 75, 100] {
        let (mut w, vassal, _) = setup();
        let owner = PlayerId(0);
        w.set_fog_disabled(true);
        for i in 0..32 {
            w.spawn_villager(owner, at(82 + i % 8, 86 + i / 8)).unwrap();
        }
        w.issue_vassal_settings(owner, vassal, crate::VassalSettings::new(50, 50, speed))
            .unwrap();
        let mut peak = 0;
        for _ in 0..120 {
            w.advance();
            peak = peak.max(w.vassal_status(vassal).unwrap().effects.builders);
        }
        let report = w.vassal_status(vassal).unwrap();
        let started = report.finished.count
            + w.economy
                .dispatch
                .sites
                .values()
                .filter(|owner| **owner == Some(vassal))
                .count() as u32;
        let current = (report.effects.builder_limit, peak, started);
        if speed == 0 {
            assert_eq!(current, (1, 0, 0));
        } else {
            assert!(
                current.0 > previous.0 && current.1 >= previous.1 && current.2 >= previous.2,
                "{speed}% produced {current:?} after {previous:?}"
            );
        }
        previous = current;
    }
    assert!(previous.1 > 0 && previous.2 > 0);
}

#[test]
fn vassal_building_speed_releases_more_of_local_income_for_construction() {
    let owner = PlayerId(0);
    for (speed, should_build) in [(25, false), (50, true), (75, true)] {
        let (mut w, vassal, _) = setup();
        w.set_fog_disabled(true);
        w.issue_vassal_settings(owner, vassal, crate::VassalSettings::new(50, 50, 0))
            .unwrap();
        advance(&mut w, 21);
        let source = TileCoord::new(87, 92);
        let tick = w.tick.0;
        let hz = w.config.tick_hz;
        w.start_match_statistics(None);
        for kind in [aoe_map::ResourceKind::Wood, aoe_map::ResourceKind::Stone] {
            assert!(w.record_worker_delivery(
                owner,
                crate::UnitKind::Villager,
                crate::CarriedResource { kind, amount: 800 },
                Some(source),
            ));
        }
        let history = w.economy.office_income.sites.clone();
        assert_eq!(history.len(), 1);
        assert_eq!(history[&vassal].recent(tick, hz), [0, 800, 0, 800]);
        let statistics = w.take_match_statistics();
        assert_eq!(statistics.realms[0].deliveries, [0, 800, 0, 800]);
        assert_eq!(statistics.realms[0].villager_deliveries, [0, 800, 0, 800]);
        w.economy.players.get_mut(&owner).unwrap().stockpile = Stockpile {
            food: 500,
            wood: 400,
            gold: 500,
            stone: 400,
        };
        w.issue_vassal_settings(owner, vassal, crate::VassalSettings::new(50, 0, speed))
            .unwrap();
        let (mut w, _) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
        assert_eq!(w.economy.office_income.sites, history);
        advance(&mut w, 40);
        assert_eq!(
            w.economy
                .dispatch
                .sites
                .values()
                .any(|owner| *owner == Some(vassal)),
            should_build,
            "{speed}% did not respect the construction reserve"
        );
    }
}
