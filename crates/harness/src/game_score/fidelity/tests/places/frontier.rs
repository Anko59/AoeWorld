use super::*;
use crate::game_score::fidelity::encounters::crowns::Frontier;

#[test]
fn the_frontier_requires_a_late_ai_stage_and_three_towns() {
    let mut world = plain();
    for (player, x) in [(0, 192), (1, 132), (2, 252)] {
        world
            .initialize_village(PlayerId(player), TileCoord::new(x, 192))
            .unwrap();
    }
    // At the town already: from further off its Steward has it repaired before they arrive.
    stand(&mut world, PlayerId(1), TileCoord::new(182, 201), 20);
    let mut source = game(&world, NO_MAP);
    assert!(source.frontiers().is_empty());
    source.late = true;
    source.public = false;
    assert!(source.frontiers().is_empty());
    source.public = true;
    let mut moments = source.moments(Kind::Frontier, 1, 1);
    assert_eq!(moments.len(), 1);
    world.start_match_statistics(None);
    let scene = Frontier::begin(&mut world, &moments[0]).unwrap();
    let mut figures = Default::default();
    scene.finish(&mut world, &mut figures);
    assert_eq!(figures["kings"], 3.0);
    assert_eq!(figures["kept"], 100.0);
    assert_eq!(figures["captured"], 0.0);
    // At one hit point the soldiers beside it only have to stay to take it, in both runs.
    let moment = &mut moments[0];
    let Cast::Siege(owner, _) = &moment.cast else {
        panic!("expected a siege")
    };
    let town = moment
        .start
        .buildings
        .iter_mut()
        .find(|b| b.player == *owner && b.kind == BuildingKind::TownCenter)
        .unwrap();
    town.hp = 1;
    let scenario = SCENARIOS.iter().position(|s| s.id == "b3").unwrap();
    for watched in [true, false] {
        let run = play::play(
            plain(),
            moment,
            Job {
                scenario,
                moment: 0,
                nudge: 0,
                watched,
            },
        )
        .unwrap();
        assert!(run.figures["captured"] >= 1.0);
        assert!(run.figures["capture"] > 0.0);
        assert!(run.figures["kept"] < 100.0);
    }
}

#[test]
fn a_late_label_does_not_make_a_save_public() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("late.json");
    let mut stage = serde_json::json!({"place":"secret","package_hash":"map","commit":"0","stage":"late","tick":600,"list":plain().stage_list()});
    for mark in [None, Some(false), Some(true)] {
        if let Some(value) = mark {
            stage["ai_game"] = serde_json::json!(value);
        }
        std::fs::write(&path, stage.to_string()).unwrap();
        let parsed = games::list(&path).unwrap();
        assert_eq!(parsed.public, mark == Some(true));
        assert_eq!(parsed.name.contains("secret"), parsed.public);
    }
}
