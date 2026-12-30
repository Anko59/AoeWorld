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
fn a_finished_deck_is_ground_art_and_a_ghost_stands() {
    let art = art_with_archer();
    let mut deck = unit(SceneUnitKind::building(66));
    deck.id = EntityId(10);
    deck.position = [4.5, 4.5];
    let drawn = |deck| super::super::world_sprite_frames(&art, &[], &[], &[deck], camera(), 0);
    let frames = drawn(deck);
    assert!(!frames.is_empty());
    assert!(frames.iter().all(|f| f.0.is_ground()));
    deck.visual = deck.visual.with_ghost(true);
    assert!(drawn(deck).iter().any(|f| !f.0.is_ground()));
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

#[wasm_bindgen_test]
fn slanted_decks_sit_on_the_bank_line_and_pick_the_baked_slope() {
    use aoe_core::{BridgeSpan, TileCoord};
    for (dx, dy, step) in [
        (8, 4, 16),
        (8, -4, -16),
        (4, 8, 16),
        (4, -8, -16),
        (8, 8, 32),
        (8, -8, -32),
        (10, 3, 10),
        (8, 0, 0),
    ] {
        let span = BridgeSpan::new(TileCoord::new(0, 10), TileCoord::new(dx, 10 + dy)).unwrap();
        let tiles = span.tiles();
        for (i, tile) in tiles.iter().enumerate() {
            let deck = unit(SceneUnitKind::bridge(dx >= dy.abs(), 1)).along_bridge(&tiles, i, true);
            assert_eq!(deck.position.map(|v| v.floor() as i32), [tile.x, tile.y]);
            let [x, y] = deck.position;
            let off = (x - 0.5) * f64::from(dy) - (y - 10.5) * f64::from(dx);
            assert!(off.abs() < 1e-5, "{dx},{dy} tile {i}");
            assert_eq!(deck.slant_cell(65) as i32, 32 + step, "{dx},{dy}");
            assert_eq!(deck.slant_cell(1), 0);
            assert_ne!(deck.facing & SceneUnit::WOODEN_DECK, 0);
        }
    }
}

#[wasm_bindgen_test]
fn slanted_decks_are_drawn_in_their_order_along_the_line() {
    use aoe_core::{BridgeSpan, TileCoord};
    // A shallow and a steep fall: tile by tile these step backwards in depth.
    for (dx, dy) in [(8, -6), (-6, 8)] {
        let start = TileCoord::new(20, 20);
        let span = BridgeSpan::new(start, TileCoord::new(20 + dx, 20 + dy)).unwrap();
        let tiles = span.tiles();
        // Ground art sorts by the depth of the ground where it stands.
        let depths: Vec<_> = (0..tiles.len())
            .map(|i| {
                let kind = SceneUnitKind::bridge(dx >= dy, 1);
                let deck = unit(kind).along_bridge(&tiles, i, false);
                crate::ground_contact::depth(deck.position, 0.0)
            })
            .collect();
        let rising = depths.windows(2).all(|d| d[0] < d[1]);
        let falling = depths.windows(2).all(|d| d[0] > d[1]);
        assert!(rising || falling, "{dx},{dy}: {depths:?}");
    }
}
