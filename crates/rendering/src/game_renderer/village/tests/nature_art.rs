//! Trees, plants and rocks find the same art as a walk of the whole list, and
//! finding it costs the same however long the list is.
use super::*;
use crate::frame_cost::{self, Counter};
use std::collections::BTreeSet;

/// Every kind and family that names a recipe. Variants only choose among the
/// five deep fish, so ten of them go round twice.
fn everything() -> Vec<SceneResource> {
    let mut things = Vec::new();
    for kind in 0..=u8::MAX {
        for visual_family in 0..=u8::MAX {
            things.extend((0..10).map(|visual_variant| SceneResource {
                highlight: 0,
                id: 1,
                position: [0.5; 2],
                kind,
                visual_variant,
                visual_family,
                elevation_meters: 0.0,
            }));
        }
    }
    things.retain(|&r| environment::identity(r).is_some());
    things
}

/// The ids the game can ask for, so a new kind joins these tests by itself.
fn known_ids(things: &[SceneResource]) -> Vec<i32> {
    let ids: BTreeSet<i32> = things
        .iter()
        .filter_map(|&r| environment::identity(r).map(|(id, _)| id))
        .collect();
    ids.into_iter().collect()
}

/// A recipe with frames of its own: `stream` standing, `stream + 1` felled.
fn recipe(base: &GameArt, unit_id: i32, stream: u32) -> crate::BuildingArt {
    let part = |stream| {
        let mut part = base.compositions[0].parts[0].clone();
        part.frame.stream = stream;
        part
    };
    crate::BuildingArt {
        unit_id,
        footprint: [1.0; 2],
        foundation_material: None,
        parts: vec![part(stream)],
        construction: Vec::new(),
        states: vec![(0, vec![part(stream + 1)])],
        damage: Vec::new(),
    }
}

fn art_of(ids: &[i32]) -> GameArt {
    let mut art = art();
    for (place, &id) in (0..).zip(ids) {
        let recipe = recipe(&art, id, 1 + 2 * place);
        art.environment.push(recipe);
    }
    art
}

fn streams(art: &GameArt, r: SceneResource) -> Vec<u32> {
    let mut found = Vec::new();
    environment::frames(art, r, 0, &mut |frame| found.push(frame.stream));
    found
}

#[wasm_bindgen_test]
fn every_look_up_gives_the_art_a_walk_of_the_list_gives() {
    let things = everything();
    let known = known_ids(&things);
    assert!(known.len() > 1);
    let backwards: Vec<i32> = known.iter().rev().copied().collect();
    let every_second: Vec<i32> = known.iter().step_by(2).copied().collect();
    let repeated: Vec<i32> = known.iter().chain(&backwards).copied().collect();
    for list in [vec![], known, backwards, every_second, repeated] {
        let art = art_of(&list);
        for &r in &things {
            let wanted = environment::identity(r).and_then(|(id, state)| {
                let place = (0..).zip(&list).find(|&(_, &held)| held == id)?.0;
                Some(1 + 2 * place + u32::from(state.is_some()))
            });
            let label = (r.kind, r.visual_family, r.visual_variant);
            assert_eq!(environment::present(&art, r), wanted.is_some(), "{label:?}");
            assert_eq!(streams(&art, r), Vec::from_iter(wanted), "{label:?}");
        }
    }
}

/// The recipes read by the parts of one frame that look for nature art.
fn read_in_a_frame(art: &GameArt, view: &[SceneResource]) -> u64 {
    frame_cost::take();
    crate::scene_resource_native_frames(art, view, camera(), 0);
    crate::scene_native_substitutes(art, &[], view, camera(), 0);
    world_sprite_frames(art, &[], view, &[], camera(), 0);
    crate::game_renderer::fog::shade_objects(&mut [], art, view, &[], 0, &|_| 1.0);
    frame_cost::take()[Counter::NatureArtEntries as usize]
}

/// What the same look-ups would read if each walked the list from its start.
fn walked_in_a_frame(art: &GameArt, view: &[SceneResource]) -> u64 {
    view.iter()
        .map(|&r| {
            let id = environment::identity(r).map(|(id, _)| id);
            let before = art
                .environment
                .iter()
                .take_while(|recipe| Some(recipe.unit_id) != id)
                .count();
            read_in_a_frame(art, &[r]) * (before as u64 + 1)
        })
        .sum()
}

#[wasm_bindgen_test]
fn a_longer_list_of_art_costs_a_frame_nothing() {
    let things = everything();
    let known = known_ids(&things);
    // One of each thing the game can draw.
    let mut seen = BTreeSet::new();
    let view: Vec<SceneResource> = things
        .into_iter()
        .filter(|&r| environment::identity(r).is_some_and(|(id, _)| seen.insert(id)))
        .collect();
    let short = art_of(&known);
    // A hundred recipes nothing in view asks for, before all the others.
    let strangers = (10_000..10_100).chain(known.iter().copied());
    let long = art_of(&Vec::from_iter(strangers));
    let read = read_in_a_frame(&short, &view);
    // Every part of a frame looks for each thing.
    assert!(read >= 4 * view.len() as u64, "{read} recipes read");
    assert_eq!(read_in_a_frame(&long, &view), read);
    // A walk reads the hundred strangers again at every look-up.
    let walked = walked_in_a_frame(&short, &view);
    assert!(walked > 20 * read, "{walked} walked, {read} read");
    assert_eq!(walked_in_a_frame(&long, &view), walked + 100 * read);
}

#[wasm_bindgen_test]
fn natural_ground_breaks_tree_rows_without_moving_targets_between_stages() {
    let mut art = art();
    for id in [349, 415] {
        art.environment.push(recipe(&art, id, 0));
    }
    let mut widths = BTreeSet::new();
    let mut offsets = BTreeSet::new();
    for x in -12..12 {
        let r = SceneResource {
            kind: 1,
            id: 7,
            position: [f64::from(x) + 0.5, 0.5],
            visual_family: 1,
            visual_variant: 0,
            highlight: 0,
            elevation_meters: 0.,
        };
        let f = scene_resource_frame(&art, r).unwrap();
        let base = art.compositions[0].parts[0].frame;
        let scale = f.size[0] / base.size[0];
        let [dx, dy] = [0, 1].map(|i| base.anchor[i] * scale - f.anchor[i]);
        assert!((0.83..1.1).contains(&scale));
        assert!(dx.abs() / 48. + dy.abs() / 24. <= 0.501);
        widths.insert(f.size[0].to_bits());
        offsets.insert(dy.to_bits());
        for kind in [1, SceneResource::CHOPPED_TREE, SceneResource::TREE_STUMP] {
            let other = scene_resource_frame(
                &art,
                SceneResource {
                    kind,
                    id: 9,
                    highlight: 1,
                    ..r
                },
            )
            .unwrap();
            assert_eq!(f.anchor, other.anchor);
            assert_eq!(f.size, other.size);
        }
        let camera = SceneCamera {
            center: r.position,
            ..camera()
        };
        let bounds = resource_sprite_bounds(r, f, camera).unwrap();
        let point = aoe_core::ScreenPoint { x: 400., y: 300. };
        assert_eq!(
            scene_resource_pick(&art, r, camera, 0, point).unwrap().0,
            bounds
        );
        let drawn = world_sprite_frames(&art, &[], &[r], &[], camera, 0);
        let (sprite, _, _, _) = drawn.last().unwrap();
        assert!(
            (f64::from(sprite.position[0] - sprite.radius[0]) * 400. + 400. - bounds[0]).abs()
                < 0.001
        );
    }
    assert!(widths.len() > 12 && offsets.len() > 12);
}
