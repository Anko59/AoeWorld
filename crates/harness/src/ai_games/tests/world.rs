use super::{Cli, options};
use crate::ai_games::record;
use clap::Parser;

#[test]
fn world_resume_needs_a_recorded_whole_map_and_keeps_its_civilisations() {
    let args = [
        "test",
        "--programs",
        "seats.json",
        "--source-package",
        "earth.json",
        "--cut",
        "world",
        "--resume-world",
        "last.save",
        "combat.json",
    ];
    assert!(Cli::try_parse_from(args).is_err());
    let recorded = || args.into_iter().chain(["--record", "film"]);
    assert!(Cli::try_parse_from(recorded()).is_ok());
    assert!(Cli::try_parse_from(recorded().chain(["--civilisations", "new.json"])).is_err());
    let mut batch = options(1, 100);
    batch.resume_world = vec!["last.save".into(), "combat.json".into()];
    batch.cut = Some("0,0,320,320".parse().unwrap());
    assert!(record::check(&batch).is_err());
}
