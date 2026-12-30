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
fn an_actor_on_a_slanted_deck_stays_in_front_of_the_next_piece() {
    let art = art_with_archer();
    let piece = |id, position| {
        let mut deck = unit(SceneUnitKind::building(66));
        deck.id = EntityId(id);
        deck.position = position;
        deck
    };
    let decks = [piece(10, [4.5, 4.5]), piece(12, [5.5, 5.5])];
    let ahead = super::super::scene_unit_depth(&art, decks[1]);
    let mut actor = unit(SceneUnitKind::ArcherStand);
    actor.id = EntityId(11);
    actor.position = [4.02, 4.02];
    let scene = [decks[0], decks[1], actor];
    let frames = super::super::world_sprite_frames(&art, &[], &[], &scene, camera(), 0);
    assert!(emitted(&frames, 11).iter().all(|d| *d > ahead));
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
    let art = art();
    // A shallow and a steep fall: tile by tile these step backwards in depth.
    for (dx, dy) in [(8, -6), (-6, 8)] {
        let start = TileCoord::new(20, 20);
        let span = BridgeSpan::new(start, TileCoord::new(20 + dx, 20 + dy)).unwrap();
        let tiles = span.tiles();
        let depths: Vec<_> = (0..tiles.len())
            .map(|i| {
                let kind = SceneUnitKind::bridge(dx >= dy, 1);
                let deck = unit(kind).along_bridge(&tiles, i, false);
                super::super::scene_unit_depth(&art, deck)
            })
            .collect();
        // Each piece clears its own art over the water.
        for (tile, depth) in tiles.iter().zip(&depths) {
            let corner = f64::from(tile.x + tile.y);
            assert!(*depth > corner + 3.0 && *depth < corner + 3.5, "{dx},{dy}");
        }
        let rising = depths.windows(2).all(|d| d[0] < d[1]);
        let falling = depths.windows(2).all(|d| d[0] > d[1]);
        assert!(rising || falling, "{dx},{dy}: {depths:?}");
    }
}
