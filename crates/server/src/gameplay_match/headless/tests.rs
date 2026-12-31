use super::{HeadlessMatch, HeadlessPlan};
use aoe_core::{PlayerId, TileCoord, WorldPosition};
use aoe_simulation::{Age, STAGE_VERSION, StageList, StagePlayer, StageUnit, Stockpile, UnitKind};

fn two_seats() -> (tempfile::TempDir, HeadlessPlan) {
    let directory = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(directory.path(), 128, 3).unwrap(),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: None,
    };
    (directory, plan)
}

#[tokio::test]
async fn ai_seats_panicking_decision_fails_the_match() {
    let (_directory, plan) = two_seats();
    let game = HeadlessMatch::start(&plan).await.unwrap();
    let session = game.seats.lock().await.fail_first_decision();
    for cap in [100, 100, 0] {
        let error = game
            .play_to_result(cap, 10, 100, 100, std::time::Duration::from_secs(2))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains(&format!("seat {session}")), "{error}");
        assert!(error.contains("divide by zero"), "{error}");
    }
}

#[derive(Debug)]
struct Greedy;

impl aoe_ai::Candidate for Greedy {
    fn name(&self) -> &'static str {
        "greedy"
    }

    fn landing(&self, ctx: &mut aoe_ai::context::Context<'_>) -> aoe_ai::candidate::Decision {
        for _ in 0..=aoe_ai::sdk_view::QUERY_LIMIT {
            std::hint::black_box(ctx.world.tick());
        }
        Ok(())
    }
}

#[tokio::test]
async fn ai_seats_query_breach_fails_game() {
    let (_directory, plan) = two_seats();
    let greedy = aoe_ai::Config {
        strategy: &Greedy,
        ..Default::default()
    };
    let game = HeadlessMatch::start_with_candidates(&plan, Some(&[greedy, Default::default()]))
        .await
        .unwrap();
    for cap in [100, 0] {
        // Limits far past the game, so only the SDK query ceiling can fail it.
        let wall = std::time::Duration::from_secs(60);
        let error = game
            .play_to_result(cap, 10, 100, 1_000_000, wall)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("SDK query ceiling"), "{error}");
    }
}

#[tokio::test]
async fn headless_limits_stop_silent_and_over_budget_games() {
    let (_directory, plan) = two_seats();
    for (idle, decisions, seconds, reason) in [
        (0, 100, 2, "idle"),
        (100, 1, 2, "decision limit"),
        (100, 100, 0, "decision wall limit"),
    ] {
        let game = HeadlessMatch::start(&plan).await.unwrap();
        let error = game
            .play_to_result(
                100,
                100,
                idle,
                decisions,
                std::time::Duration::from_secs(seconds),
            )
            .await
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

/// Gives its first economy decision to the reference and then sends nothing: what keeps
/// working is the realm itself, through the Stewards it set up.
#[derive(Debug)]
struct OneEconomyOrder(std::sync::atomic::AtomicBool);

impl aoe_ai::Candidate for OneEconomyOrder {
    fn name(&self) -> &'static str {
        "one-economy-order"
    }

    fn economy(&self, ctx: &mut aoe_ai::context::Context<'_>) -> aoe_ai::candidate::Decision {
        if self.0.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        aoe_ai::candidate::Reference.economy(ctx)
    }
}

#[tokio::test]
async fn a_seat_with_no_orders_whose_realm_keeps_working_is_not_idle() {
    static ONE: OneEconomyOrder = OneEconomyOrder(std::sync::atomic::AtomicBool::new(false));
    let (_directory, plan) = two_seats();
    let quiet = aoe_ai::Config {
        strategy: &ONE,
        ..Default::default()
    };
    let game = HeadlessMatch::start_with_candidates(&plan, Some(&[quiet, Default::default()]))
        .await
        .unwrap();
    let hz = u64::from(game.gameplay().tick_hz().await);
    // Three one-minute windows: the first seat sends nothing after its first decision.
    let wall = std::time::Duration::from_secs(600);
    let result = game
        .play_to_result(hz * 60 * 3, 100, 1, 1_000_000, wall)
        .await;
    let delivered = game
        .gameplay()
        .inspect_scale_world(|world| {
            world
                .players()
                .map(|e| world.recent_deliveries(e.player).iter().sum::<u64>())
                .sum::<u64>()
        })
        .await;
    assert!(delivered > 0, "the realm gathered nothing: {delivered}");
    let outcome = result.map(|r| r.ended_at_tick);
    assert!(outcome.is_ok(), "a working realm was failed: {outcome:?}");
}

/// A list of realms of so many villagers each, as `(player, villagers)`.
fn realms(sizes: &[(u16, i32)]) -> StageList {
    let players = sizes.iter().map(|&(player, _)| StagePlayer {
        player: PlayerId(player),
        age: Age::Dark,
        stockpile: Stockpile::default(),
    });
    let units = sizes.iter().flat_map(|&(player, villagers)| {
        (0..villagers).map(move |n| StageUnit {
            player: PlayerId(player),
            kind: UnitKind::Villager,
            position: WorldPosition::from_tile_center(TileCoord::new(
                40 + n,
                40 + 8 * i32::from(player),
            ))
            .unwrap(),
        })
    });
    StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: players.collect(),
        buildings: Vec::new(),
        units: units.collect(),
        civilisations: None,
    }
}

async fn people(game: &HeadlessMatch) -> Vec<(u16, bool)> {
    let slots = game.gameplay().slot_infos().await;
    slots.iter().map(|s| (s.player.0, s.human)).collect()
}

#[tokio::test]
async fn the_person_of_a_stage_takes_player_zero_or_the_smallest_realm() {
    let (_directory, mut plan) = two_seats();
    plan.human = true;
    for (sizes, seats) in [
        (&[(1, 20), (2, 3)], [(1, false), (2, true)]),
        (&[(0, 20), (2, 3)], [(0, true), (2, false)]),
    ] {
        let (game, _) = HeadlessMatch::from_stage(&plan, &realms(sizes))
            .await
            .unwrap();
        assert_eq!(people(&game).await, seats);
        // The counted slices play on from a snapshot: the same seat stays the person's.
        let bytes = game.snapshot_bytes().await.unwrap();
        let again = HeadlessMatch::from_snapshot(&plan, &bytes, None, None)
            .await
            .unwrap();
        assert_eq!(people(&again).await, seats);
    }
}
