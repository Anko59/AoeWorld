use super::*;

fn army() -> (GameWorld, Vec<EntityId>) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let ids = (0..9)
        .map(|i| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                WorldPosition::new((100 + i % 3) * 1024, (100 + i / 3) * 1024),
            )
            .unwrap()
        })
        .collect();
    (w, ids)
}

#[test]
fn a_move_decided_ahead_plays_as_one_decided_on_the_spot() {
    let at = WorldPosition::new(130 * 1024, 120 * 1024);
    for (attack_move, queued) in [(false, false), (true, false), (false, true)] {
        let (mut inline, ids) = army();
        let (mut ahead, _) = army();
        let request = FormationMoveRequest {
            player: PlayerId(0),
            ids: &ids,
            form: Formation::Line,
            destination: at,
            queued,
            attack_move,
        };
        let prepared = ahead.prepare_formation_moves(&[Some(request)]).remove(0);
        assert!(prepared.is_some());
        let a = inline.issue_player_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            at,
            queued,
            attack_move,
        );
        let b = ahead.issue_prepared_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            at,
            queued,
            attack_move,
            prepared,
        );
        assert_eq!(a, b);
        for _ in 0..40 {
            inline.advance();
            ahead.advance();
        }
        assert_eq!(inline.canonical_hash(), ahead.canonical_hash());
    }
}

#[test]
fn a_refusal_decided_ahead_is_the_refusal_given_on_the_spot() {
    let (mut inline, ids) = army();
    let (mut ahead, _) = army();
    let at = WorldPosition::new(130 * 1024, 120 * 1024);
    let request = FormationMoveRequest {
        player: PlayerId(1),
        ids: &ids,
        form: Formation::Line,
        destination: at,
        queued: false,
        attack_move: false,
    };
    let prepared = ahead
        .prepare_formation_moves(&[Some(request), None])
        .remove(0);
    let a =
        inline.issue_player_formation_move(PlayerId(1), &ids, Formation::Line, at, false, false);
    let b = ahead.issue_prepared_formation_move(
        PlayerId(1),
        &ids,
        Formation::Line,
        at,
        false,
        false,
        prepared,
    );
    assert!(a.is_err());
    assert_eq!(a, b);
}
