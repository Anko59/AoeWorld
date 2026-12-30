//! A loaded game goes on like the one that kept running: a held man who has
//! turned on his way is let go at the same place.
use super::{at, look};
use crate::game_world::combat::office::walk::Way;
use crate::{GameWorld, UnitKind};
use aoe_core::{PlayerId, Seed, WorldConfig, WorldPosition};

fn field() -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    world
}

fn let_go(world: &mut GameWorld, id: aoe_core::EntityId) -> WorldPosition {
    world.release_held_attacker(id, &mut Vec::new());
    world.unit(id).unwrap().position
}

#[test]
fn a_loaded_game_lets_a_walking_man_go_where_the_kept_one_does() {
    let mut kept = field();
    let marksman = kept
        .spawn_kind(PlayerId(0), UnitKind::Arbalester, at(96, 100))
        .unwrap();
    let villager = kept
        .spawn_kind(PlayerId(1), UnitKind::Villager, at(108, 100))
        .unwrap();
    kept.issue_attack(PlayerId(0), marksman, villager).unwrap();
    assert!(kept.hold_clash(&[marksman], &[villager]));
    for _ in 0..2 * u64::from(kept.config().tick_hz) {
        kept.advance();
    }
    // He turned on his way, at a place the map does not show him.
    let battle = kept.combat.held.members[&marksman];
    let entry = kept.combat.held.battles.get_mut(&battle).unwrap();
    let member = entry.members.get_mut(&marksman).unwrap();
    member.way = Way {
        out: at(96, 104),
        stands: member.way.stands,
    };

    let saved = kept.snapshot([0; 32]).unwrap();
    let mut loaded = field();
    loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    assert!(loaded.combat.held.members.contains_key(&marksman));

    for _ in 0..u64::from(kept.config().tick_hz) {
        kept.advance();
        loaded.advance();
    }
    let stood = let_go(&mut kept, marksman);
    assert_ne!(stood, at(96, 100), "he had not walked");
    assert_eq!(let_go(&mut loaded, marksman), stood);
}
