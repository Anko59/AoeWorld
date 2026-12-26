use super::*;

fn header() -> GameHeader {
    GameHeader {
        revision: "test".to_owned(),
        save: "start".to_owned(),
        start_tick: 5,
        tick_hz: 10,
        initial_hash: [1; 32],
        cut: None,
    }
}

fn view(player: u16) -> Vec<HumanView> {
    vec![HumanView {
        player: aoe_core::PlayerId(player),
        region: aoe_core::TileRect::from_xywh(0, 0, 8, 8),
        unit_zoom: true,
    }]
}

#[test]
fn a_running_game_is_followed_to_its_last_mark_and_then_to_its_end() {
    let folder = tempfile::tempdir().unwrap();
    let marks = Marks {
        reached_every: 10,
        hash_every: 20,
    };
    let mut game = GameRecorder::create(folder.path(), header(), marks).unwrap();
    let mut reader = GameReader::open(folder.path()).unwrap();
    assert_eq!(reader.header, header());
    assert_eq!(reader.step(5).unwrap().err(), Some(Progress::Waiting));
    for tick in 5..13 {
        let views = view(u16::from(tick >= 7));
        game.stepped(tick, Vec::new(), &views, || [tick as u8; 32])
            .unwrap();
    }
    // Ticks 5 to 9 are complete at the mark of tick 10; the rest is not known.
    assert_eq!(reader.step(5).unwrap().ok().unwrap().views, Some(view(0)));
    assert_eq!(reader.step(6).unwrap().ok().unwrap().views, None);
    assert_eq!(reader.step(7).unwrap().ok().unwrap().views, Some(view(1)));
    for tick in 8..10 {
        assert!(reader.step(tick).unwrap().is_ok());
    }
    assert_eq!(reader.step(10).unwrap().err(), Some(Progress::Waiting));
    for tick in 13..23 {
        game.stepped(tick, Vec::new(), &view(1), || [tick as u8; 32])
            .unwrap();
    }
    game.end(23).unwrap();
    for tick in 10..23 {
        let played = reader.step(tick).unwrap().ok().unwrap();
        assert_eq!(played.hash, (tick == 19).then_some([19; 32]));
    }
    assert_eq!(reader.step(23).unwrap().err(), Some(Progress::Ended));
}

/// Playing can begin at any tick, also between two marks, with every order from there on.
#[test]
fn a_reader_passes_over_the_steps_before_a_tick() {
    let folder = tempfile::tempdir().unwrap();
    let marks = Marks {
        reached_every: 10,
        hash_every: 20,
    };
    let mut game = GameRecorder::create(folder.path(), header(), marks).unwrap();
    for tick in 5..23 {
        game.stepped(tick, Vec::new(), &view(tick as u16), || [tick as u8; 32])
            .unwrap();
    }
    game.end(23).unwrap();
    for from in [6, 10, 13, 22] {
        let mut reader = GameReader::open(folder.path()).unwrap();
        let at = reader.skip_to(from).unwrap().unwrap();
        assert_eq!(at.views, Some(view(from as u16 - 1)));
        for tick in from..23 {
            let played = reader.step(tick).unwrap().ok().unwrap();
            assert_eq!(played.views, Some(view(tick as u16)), "from {from}");
        }
        assert_eq!(reader.step(23).unwrap().err(), Some(Progress::Ended));
    }
    let mut reader = GameReader::open(folder.path()).unwrap();
    assert!(reader.skip_to(24).unwrap().is_none());
}
