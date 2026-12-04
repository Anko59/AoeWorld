use super::*;
use crate::Stockpile;
use aoe_core::{Seed, TileRect, WorldConfig};

#[path = "tests/church.rs"]
mod church_tests;
#[path = "tests/expansion.rs"]
mod expansion_tests;
#[path = "tests/intelligence.rs"]
mod intelligence_tests;

fn realm() -> (GameWorld, EntityId) {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let home = world
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            TileRect::from_xywh(18, 18, 4, 4),
            true,
        )
        .unwrap();
    (world, home)
}

fn two_province_realm() -> (GameWorld, EntityId, [TileCoord; 2]) {
    use aoe_map::{ChunkRun, Province, ProvinceAtlas};

    let (mut world, _) = realm();
    let home = world
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            TileRect::from_xywh(18, 30, 4, 4),
            true,
        )
        .unwrap();
    assert_ne!(home, EntityId(0));
    let seats = [TileCoord::new(44, 40), TileCoord::new(74, 42)];
    world.install_provinces(ProvinceAtlas {
        side: 96,
        provinces: seats
            .into_iter()
            .zip([1, 2])
            .zip([4, 5])
            .map(|((seat, id), chunk)| Province {
                id,
                area: 1024,
                centre: seat,
                seat,
                harbour: None,
                terrain: Default::default(),
                resources: Default::default(),
                runs: vec![ChunkRun {
                    chunk,
                    start: 0,
                    len: 1024,
                }],
                neighbors: Vec::new(),
            })
            .collect(),
    });
    (world, home, seats)
}

#[test]
fn a_ruler_commissions_the_top_office_and_its_lower_offices_report() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(45, 37);
    let scout = world
        .spawn_kind(
            player,
            UnitKind::Scout,
            WorldPosition::from_tile_center(site).unwrap(),
        )
        .unwrap();
    assert!(
        world
            .issue_civic_order(PlayerId(1), home, CivicGoal::Watch, site)
            .is_err()
    );
    assert!(
        world
            .office(OfficeId::realm(player, OfficeRank::Spymaster))
            .is_none()
    );
    let office = world
        .issue_civic_order(player, home, CivicGoal::Watch, site)
        .unwrap();
    assert_eq!(office.rank, OfficeRank::Spymaster);
    for _ in 0..world.config().tick_hz * 7 {
        world.advance();
    }
    let captain = world
        .offices()
        .find(|row| row.id.rank == OfficeRank::RangerCaptain)
        .unwrap();
    let outrider = world
        .offices()
        .find(|row| row.id.rank == OfficeRank::Outrider)
        .unwrap();
    assert_eq!(captain.parent, Some(office));
    assert_eq!(outrider.parent, Some(captain.id));
    assert_eq!(outrider.holder, Some(scout));
    assert_eq!(outrider.territory.seat, site);
    let outrider = outrider.id;
    assert!(world.office(office).unwrap().last_report.is_some());
    let border = TileCoord::new(47, 42);
    assert!(!world.issue_civic_intent(PlayerId(1), outrider, CivicGoal::Watch, border));
    assert!(world.issue_civic_intent(player, outrider, CivicGoal::Watch, border));
    for _ in 0..world.config().tick_hz * 6 {
        world.advance();
    }
    assert_eq!(
        world
            .office(outrider)
            .unwrap()
            .intent(world.tick.0)
            .unwrap()
            .at,
        border
    );
}

#[test]
fn a_regional_annex_order_uses_the_province_seat() {
    use aoe_map::{ChunkRun, Province, ProvinceAtlas};

    let (mut world, home) = realm();
    let player = PlayerId(0);
    let seat = TileCoord::new(46, 38);
    let selected = TileCoord::new(42, 41);
    world.install_provinces(ProvinceAtlas {
        side: 96,
        provinces: vec![Province {
            id: 1,
            area: 1024,
            centre: seat,
            seat,
            harbour: None,
            terrain: Default::default(),
            resources: Default::default(),
            runs: vec![ChunkRun {
                chunk: 4,
                start: 0,
                len: 1024,
            }],
            neighbors: Vec::new(),
        }],
    });
    world
        .issue_civic_order(player, home, CivicGoal::Settle, selected)
        .unwrap();
    for _ in 0..4 {
        world.advance();
    }
    let margrave = world
        .issue_civic_command(
            player,
            home,
            CivicReceiver::Region(selected),
            CivicGoal::Annex,
            selected,
        )
        .unwrap();
    let intent = world
        .office(margrave)
        .unwrap()
        .intent(world.tick.0)
        .unwrap();
    assert_eq!(intent.at, seat);
}

#[test]
fn commissioning_from_a_second_town_keeps_the_same_realm_office() {
    let (mut world, first_home) = realm();
    let player = PlayerId(0);
    let second_home = world
        .insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(50, 37, 4, 4),
            true,
        )
        .unwrap();
    let first = world
        .issue_civic_order(player, first_home, CivicGoal::Watch, TileCoord::new(31, 26))
        .unwrap();
    let second = world
        .issue_civic_order(
            player,
            second_home,
            CivicGoal::Scout,
            TileCoord::new(52, 33),
        )
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(world.office(second).unwrap().holder, Some(second_home));
    assert_eq!(world.civic_cards(player, first_home).unwrap().len(), 1);
}

#[test]
fn losing_an_outrider_vacates_only_its_seat_and_the_captain_replaces_it() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(45, 37);
    let position = WorldPosition::from_tile_center(site).unwrap();
    let scout = world.spawn_kind(player, UnitKind::Scout, position).unwrap();
    let head = world
        .issue_civic_order(player, home, CivicGoal::Watch, site)
        .unwrap();
    let second = world.config().tick_hz;
    for _ in 0..second * 6 {
        world.advance();
    }
    let id = world
        .office_held_by(OfficeRank::Outrider, scout)
        .unwrap()
        .id;
    world.issue_delete(player, &[scout]).unwrap();
    world.advance();
    assert_eq!(world.office(id).unwrap().holder, None);
    assert_eq!(world.office(head).unwrap().holder, Some(home));
    let successor = world.spawn_kind(player, UnitKind::Scout, position).unwrap();
    for _ in 0..second * 6 {
        world.advance();
    }
    assert_eq!(world.office(id).unwrap().holder, Some(successor));
    assert_eq!(world.office(head).unwrap().holder, Some(home));
}

#[test]
fn a_frontier_request_respects_a_generals_direct_order() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(45, 37);
    let general = world
        .spawn_kind(
            player,
            UnitKind::General,
            WorldPosition::from_tile_center(site).unwrap(),
        )
        .unwrap();
    let root = world
        .issue_civic_order(player, home, CivicGoal::Settle, site)
        .unwrap();
    assert_eq!(
        world.civic_guard(world.office(root).unwrap(), site),
        Some(general)
    );
    world
        .issue_general_move(
            player,
            general,
            WorldPosition::from_tile_center(TileCoord::new(39, 38)).unwrap(),
        )
        .unwrap();
    assert_eq!(world.civic_guard(world.office(root).unwrap(), site), None);
}

#[test]
fn civic_cards_are_private_to_the_headquarters_owner() {
    let (mut world, home) = realm();
    let at = TileCoord::new(47, 42);
    let player = PlayerId(0);
    world
        .issue_civic_order(player, home, CivicGoal::Watch, at)
        .unwrap();
    assert!(world.civic_cards(PlayerId(1), home).is_none());
    let offices = world.civic_cards(player, home).unwrap();
    assert_eq!(offices.len(), 1);
    assert_eq!(offices[0].rank, OfficeRank::Spymaster);
    assert_eq!(offices[0].intent.unwrap().at, at);
}

#[test]
fn the_abbot_stores_a_relic_through_the_normal_monk_order() {
    let (mut world, _) = GameWorld::relic_demo(Seed(8)).unwrap();
    let player = PlayerId(0);
    let home = world
        .insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(57, 57, 4, 4),
            true,
        )
        .unwrap();
    let monastery = world
        .player_buildings_of(player, BuildingKind::Monastery)
        .next()
        .unwrap()
        .id;
    let order = world
        .issue_civic_order(player, home, CivicGoal::Relics, TileCoord::new(70, 66))
        .unwrap();
    assert_eq!(order.rank, OfficeRank::Archbishop);
    for _ in 0..800 {
        world.advance();
        if world.monastery_relic_count(monastery) != 0 {
            break;
        }
    }
    assert_eq!(world.monastery_relic_count(monastery), 1);
    assert_eq!(world.civic_outcomes().church_relics, 1);
    let abbot = world
        .offices()
        .find(|office| office.id.rank == OfficeRank::Abbot)
        .unwrap();
    let monk = world.unit(abbot.holder.unwrap()).unwrap();
    assert_eq!(monk.kind, UnitKind::Monk);
    assert_eq!(monk.player, player);
    assert!(
        world
            .building(monastery)
            .unwrap()
            .footprint
            .contains(abbot.territory.seat)
    );
}

#[test]
fn a_pioneer_founds_a_town_and_seats_a_prefect() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let state = world.economy.players.get_mut(&player).unwrap();
    state.age = crate::Age::Castle;
    state.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let site = TileCoord::new(45, 37);
    world
        .spawn_villager(
            player,
            WorldPosition::from_tile_center(TileCoord::new(43, 38)).unwrap(),
        )
        .unwrap();
    let order = world
        .issue_civic_order(player, home, CivicGoal::Settle, site)
        .unwrap();
    assert_eq!(order.rank, OfficeRank::Viceroy);
    for _ in 0..6_000 {
        world.advance();
        if world.building_at(site).is_some_and(|id| {
            world
                .office(OfficeId::new(id, OfficeRank::Prefect))
                .is_some_and(|prefect| prefect.holder.is_some())
        }) {
            break;
        }
    }
    let built = world
        .building_at(site)
        .expect("Pioneer founded a Town Center");
    let town = world.building(built).unwrap();
    assert_eq!(town.kind, BuildingKind::TownCenter);
    assert!(town.is_complete());
    let prefect = world
        .office(OfficeId::new(built, OfficeRank::Prefect))
        .unwrap();
    assert!(prefect.holder.is_some());
    assert_eq!(prefect.parent.unwrap().rank, OfficeRank::Steward);
    assert_eq!(world.civic_outcomes().expansion_towns, 1);

    world
        .issue_civic_order(player, home, CivicGoal::Develop, site)
        .unwrap();
    for _ in 0..6_000 {
        world.advance();
        if [
            BuildingKind::House,
            BuildingKind::Market,
            BuildingKind::WatchTower,
        ]
        .into_iter()
        .all(|kind| {
            world
                .player_buildings_of(player, kind)
                .any(|b| b.is_complete())
        }) {
            break;
        }
    }
    for kind in [
        BuildingKind::House,
        BuildingKind::Market,
        BuildingKind::WatchTower,
    ] {
        assert!(
            world
                .player_buildings_of(player, kind)
                .any(|b| b.is_complete()),
            "frontier built {kind:?}; sites: {:?}; offices: {:?}",
            world
                .player_buildings_of(player, kind)
                .map(|building| (building.id, building.progress_permille()))
                .collect::<Vec<_>>(),
            world
                .offices()
                .filter(|office| matches!(
                    office.id.rank,
                    OfficeRank::Pioneer | OfficeRank::Margrave
                ))
                .map(|office| (
                    office.id,
                    office.intent(world.tick.0),
                    office.last_report.as_ref()
                ))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn civic_tracks_give_the_same_result_at_one_and_four_workers() {
    let run = |workers| {
        let (mut world, home) = realm();
        let player = PlayerId(0);
        let at = TileCoord::new(42, 33);
        world
            .spawn_kind(
                player,
                UnitKind::Scout,
                WorldPosition::from_tile_center(at).unwrap(),
            )
            .unwrap();
        world
            .issue_civic_order(player, home, CivicGoal::Watch, at)
            .unwrap();
        world
            .issue_civic_order(player, home, CivicGoal::Settle, TileCoord::new(38, 35))
            .unwrap();
        let monastery = TileCoord::new(30, 55);
        world
            .insert_building(
                player,
                BuildingKind::Monastery,
                TileRect::from_xywh(30, 55, 3, 3),
                true,
            )
            .unwrap();
        world
            .spawn_kind(
                player,
                UnitKind::Monk,
                WorldPosition::from_tile_center(TileCoord::new(29, 55)).unwrap(),
            )
            .unwrap();
        world
            .issue_civic_order(player, home, CivicGoal::Balance, monastery)
            .unwrap();
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                for _ in 0..250 {
                    world.advance();
                }
                assert!(
                    world
                        .civic_cards(player, home)
                        .unwrap()
                        .iter()
                        .any(|office| {
                            office.rank == OfficeRank::Abbot && office.holder.is_some()
                        })
                );
                world.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}
