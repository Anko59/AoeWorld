//! A hunter's arrow hurts when it lands, never while the bow is drawn.
use super::*;

fn hunt(kind: AnimalKind) -> (GameWorld, EntityId, EntityId) {
    let mut w = world();
    let hunter = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let game = w.spawn_animal(kind, at(103, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[hunter], game).unwrap();
    (w, hunter, game)
}

#[test]
fn game_is_hurt_on_the_tick_the_hunters_arrow_lands() {
    for kind in AnimalKind::ALL.into_iter().filter(|kind| kind.huntable()) {
        let (mut w, hunter, game) = hunt(kind);
        let whole = w.animal(game).unwrap().hp;
        w.advance();
        let drawn = w.native_attack_started(hunter).unwrap();
        while w.projectiles().next().is_none() {
            assert_eq!(w.animal(game).unwrap().hp, whole, "{kind:?}: only drawing");
            assert!(w.tick().0 < drawn.0 + 60, "{kind:?}: no arrow");
            w.advance();
        }
        let shot = *w.projectiles().next().unwrap();
        let draw = (crate::HUNTER_WINDUP_MILLIS * u64::from(w.config().tick_hz)).div_ceil(1000);
        assert_eq!(shot.launched.0, drawn.0 + draw, "{kind:?}");
        assert_eq!((shot.attacker, shot.target), (hunter, game));
        while w.tick() < shot.impact {
            assert_eq!(w.animal(game).unwrap().hp, whole, "{kind:?}: in flight");
            w.advance();
        }
        assert!(w.animal(game).unwrap().hp < whole, "{kind:?}");
    }
}

#[test]
fn a_saved_hunter_keeps_its_drawn_bow() {
    let (mut w, hunter, game) = hunt(AnimalKind::Deer);
    run(&mut w, 5);
    let drawn = w.native_attack_started(hunter);
    assert!(drawn.is_some());
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(loaded.native_attack_started(hunter), drawn);
    let whole = loaded.animal(game).unwrap().hp;
    run(&mut loaded, 40);
    assert!(loaded.animal(game).unwrap().hp < whole);
}
