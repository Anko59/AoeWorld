use super::{Options, run};

fn options(games: u32, seats: usize) -> Options {
    Options {
        games,
        seats,
        side_tiles: 64,
        ticks: 10,
        sample_ticks: 10,
        seed: 1,
        workers: 1,
        out: std::env::temp_dir().join("ai-games-unused.jsonl"),
        packages: std::env::temp_dir().join("ai-games-unused"),
    }
}

#[test]
fn a_game_needs_two_seats_and_at_least_one_game() {
    assert!(run(options(0, 2)).is_err());
    assert!(run(options(1, 1)).is_err());
}
