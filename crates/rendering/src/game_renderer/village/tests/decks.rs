use super::tests::{art, camera, unit};
use super::*;
use aoe_core::EntityId;
use wasm_bindgen_test::wasm_bindgen_test;

/// One drawn cell in each of the sixteen directions of a native actor.
fn art_with_archer() -> GameArt {
    let mut art = art();
    art.actors = vec![Vec::new(); 135];
    art.actors[SceneUnitKind::ArcherStand.actor_slot().unwrap()] = (0..16)
        .map(|i| GameFrame {
            stream: 0,
            atlas: crate::AtlasAddress::new(8, [i as f32 / 2048.0, 0.0, 0.01, 0.02]),
            size: [20.0, 40.0],
            anchor: [10.0, 40.0],
        })
        .collect();
    art
}

fn emitted(frames: &[(Sprite, GameFrame, f64, u64)], id: u64) -> Vec<f64> {
    // Standing parts only: a cast shadow lies on the ground plane.
    frames
        .iter()
        .filter(|f| f.3 == id && f.0.pages[3] & Sprite::GROUND == 0)
        .map(|f| f.2)
        .collect()
}

#[wasm_bindgen_test]
fn an_actor_on_a_bridge_deck_stays_in_front_of_the_flat_piece_at_every_corner() {
    let art = art_with_archer();
    let mut deck = unit(SceneUnitKind::building(66));
    deck.id = EntityId(10);
    deck.position = [4.5, 4.5];
    let deck_depth = super::super::scene_unit_depth(&art, deck);
    // The far corner of the tile is a whole depth unit shallower than its centre,
    // which left the actor behind the deck that it stands on.
    for corner in [[4.02, 4.02], [4.98, 4.02], [4.02, 4.98], [4.98, 4.98]] {
        let mut actor = unit(SceneUnitKind::ArcherStand);
        actor.id = EntityId(11);
        actor.position = corner;
        let frames = super::super::world_sprite_frames(&art, &[], &[], &[deck, actor], camera(), 0);
        let depths = emitted(&frames, 11);
        assert!(!depths.is_empty(), "actor drawn at {corner:?}");
        assert!(
            depths.iter().all(|d| *d > deck_depth),
            "{corner:?} behind the deck: {depths:?} vs {deck_depth}"
        );
    }
}

#[wasm_bindgen_test]
fn an_actor_off_the_bridge_keeps_its_ground_depth() {
    let art = art_with_archer();
    let mut deck = unit(SceneUnitKind::building(66));
    deck.id = EntityId(10);
    deck.position = [4.5, 4.5];
    let mut actor = unit(SceneUnitKind::ArcherStand);
    actor.id = EntityId(11);
    actor.position = [6.5, 4.5];
    let frames = super::super::world_sprite_frames(&art, &[], &[], &[deck, actor], camera(), 0);
    for depth in emitted(&frames, 11) {
        assert_eq!(depth, super::super::scene_unit_depth(&art, actor));
    }
}

#[wasm_bindgen_test]
fn wooden_deck_and_ghost_share_the_alternate_and_fall_back_to_stone() {
    let mut art = art();
    let recipe = &mut art.compositions[0];
    recipe.unit_id = 606;
    let wood = recipe.parts.remove(1);
    let timber = wood.frame.atlas;
    recipe.parts.truncate(1);
    let stone = recipe.parts[0].frame.atlas;
    assert_ne!(timber, stone);
    let draw = |art: &GameArt, deck| {
        super::super::world_sprite_frames(art, &[], &[], &[deck], camera(), 0)[0]
            .1
            .atlas
    };
    let deck = unit(SceneUnitKind::BridgeAMiddle);
    let wooden = deck.with_bridge_material(true);
    assert_eq!(draw(&art, wooden), stone);
    art.compositions[0].states.push((5, vec![wood]));
    assert_eq!(draw(&art, deck), stone);
    assert_eq!(draw(&art, wooden), timber);
    assert_eq!(
        draw(
            &art,
            SceneUnit {
                visual: wooden.visual.with_ghost(true),
                ..wooden
            }
        ),
        timber
    );
}
