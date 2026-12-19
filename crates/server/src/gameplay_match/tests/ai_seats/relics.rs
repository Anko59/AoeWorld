use super::*;

#[tokio::test]
async fn a_castle_age_rust_ai_builds_a_monastery_and_banks_a_relic_in_skirmish() {
    use crate::gameplay_match::{flat, launch};
    use aoe_simulation::{Age, LateGameSeat};

    let (package, pages) = flat::package(flat::FlatMap {
        tiles_per_side: 128,
        seed: 7,
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    crate::map_store::persist_prepared(Some(dir.path()), &package, &pages, &[], &[], &[]).unwrap();
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: Some(dir.path().to_owned()),
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: dir.path().to_owned(),
    };
    let state = AppState::new(&config, "ai-relic-skirmish").unwrap();
    let game = launch(
        &state,
        package,
        vec![true, false],
        MatchRules::default().with_seed(7),
    )
    .await
    .unwrap()
    .service;
    const HZ: u32 = 4;
    let ai = aoe_core::PlayerId(1);
    {
        let mut world = game.world.write().await;
        world.set_tick_hz(HZ);
        let center = world
            .buildings()
            .find(|b| b.kind == BuildingKind::TownCenter && b.player == ai)
            .unwrap()
            .footprint
            .min;
        world
            .seed_late_game(
                ai,
                center,
                &LateGameSeat {
                    age: Age::Castle,
                    villagers: 8,
                    buildings: vec![
                        (BuildingKind::House, 2),
                        (BuildingKind::Barracks, 1),
                        (BuildingKind::ArcheryRange, 1),
                        (BuildingKind::Blacksmith, 1),
                        (BuildingKind::Stable, 1),
                    ],
                    radius: 16,
                    stockpile: 4_000,
                    ..LateGameSeat::default()
                },
            )
            .unwrap();
        assert_eq!(world.player_economy(ai).unwrap().age, Age::Castle);

        let distance = |at: aoe_core::WorldPosition| {
            let tile = at.tile_floor();
            i64::from(tile.x - center.x).pow(2) + i64::from(tile.y - center.y).pow(2)
        };
        let (_, at) = world
            .ground_relics()
            .min_by_key(|&(_, at)| distance(at))
            .unwrap();
        assert!(
            distance(at) <= 45_i64.pow(2),
            "the fixture needs a nearby relic"
        );
        // Keep a naturally seeded relic visible without occupying its pickup tile.
        let tile = at.tile_floor();
        let watch = [(-3, 0), (3, 0), (0, -3), (0, 3)]
            .into_iter()
            .map(|(dx, dy)| TileCoord::new(tile.x + dx, tile.y + dy))
            .find(|&tile| world.tile_passable(tile))
            .unwrap();
        world
            .spawn_kind(
                ai,
                UnitKind::TradeCart,
                aoe_core::WorldPosition::from_tile_center(watch).unwrap(),
            )
            .unwrap();
        // Start a builder beside the scouting cart so construction needn't
        // wait for a villager to cross the map.
        let builder = [(0, -1), (0, 1), (-1, 0), (1, 0)]
            .into_iter()
            .map(|(dx, dy)| TileCoord::new(watch.x + dx, watch.y + dy))
            .find(|&tile| world.tile_passable(tile))
            .unwrap();
        world
            .spawn_villager(
                ai,
                aoe_core::WorldPosition::from_tile_center(builder).unwrap(),
            )
            .unwrap();
        assert_eq!(
            world.visibility(ai, tile),
            aoe_simulation::TileVisibility::Visible
        );
    }

    *state.gameplay.write().await = game.clone();
    let mut seats = SteppedSeats::new(&state, &game).await;
    assert_eq!(seats.len(), 1);

    let mut finished_monastery = false;
    let mut payment_tick = None;
    let gold = |world: &aoe_simulation::GameWorld| world.player_economy(ai).unwrap().stockpile.gold;
    for tick in 1..=480 * HZ {
        let previous_gold = gold(&*game.world.read().await);
        // The AI built the Monastery and banked the relic. Stop new spending
        // orders so the next gold payment can be measured exactly.
        if payment_tick.is_none() {
            seats.before_tick(&game).await.unwrap();
        }
        game.tick().await;
        let world = game.world.read().await;
        for monastery in world
            .buildings()
            .filter(|b| b.kind == BuildingKind::Monastery && b.player == ai && b.is_complete())
        {
            finished_monastery = true;
            if world.monastery_relic_count(monastery.id) > 0 {
                // The first payment comes two game seconds after the deposit.
                payment_tick.get_or_insert(tick + 2 * HZ);
            }
        }
        if payment_tick == Some(tick) {
            assert_eq!(gold(&world), previous_gold + 1, "first relic gold payment");
            return;
        }
    }
    let orders = game
        .ai_order_log()
        .into_iter()
        .rev()
        .filter(|order| {
            order.player == ai
                && ["Monastery", "Monk", "Relic"]
                    .iter()
                    .any(|kind| order.order.contains(kind))
        })
        .take(12)
        .collect::<Vec<_>>();
    let world = game.world.read().await;
    let buildings = world
        .buildings()
        .filter(|building| building.player == ai)
        .map(|building| {
            (
                building.kind,
                building.footprint.min,
                building.is_complete(),
            )
        })
        .collect::<Vec<_>>();
    assert!(
        finished_monastery,
        "the Rust AI never finished a Monastery: {orders:?}; buildings: {buildings:?}"
    );
    panic!(
        "the Rust AI never banked a relic and received its first payment: {orders:?}; stockpile: {:?}",
        world.player_economy(ai).unwrap().stockpile,
    );
}
