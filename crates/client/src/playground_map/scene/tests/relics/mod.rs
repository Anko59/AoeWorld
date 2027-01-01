use super::review_tests::{client_with_backend, contact_scene};
use crate::playground::game::village::relics;
use crate::unit_visuals::Pose;
use aoe_core::EntityId;
use aoe_protocol::{GroundRelic, RelicView, UnitKind};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
async fn visible_relics_and_monk_carry_art_follow_the_subscription() {
    let scene = contact_scene();
    let mut client = client_with_backend(&scene, Some("canvas")).await;
    let id = EntityId(1);
    let monk = client.units.get_mut(&id).unwrap();
    monk.kind = UnitKind::Monk;
    let ground = GroundRelic {
        id: EntityId(20),
        position: monk.position,
    };
    client.revision = 7;
    relics::sync(
        &mut client,
        RelicView {
            revision: 7,
            ground: vec![ground],
            carriers: vec![id],
            ..RelicView::default()
        },
    );
    assert_eq!(relics::ground(&client), [ground]);
    assert_eq!(
        super::actors::shown_pose(&client, &client.units[&id]).1,
        Pose::MonkWithRelicStand
    );
    client.revision += 1;
    assert!(relics::ground(&client).is_empty());
    assert!(!relics::carries(&client, id));
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn placement_preview_rejects_a_relic_on_the_interior_tile() {
    use crate::playground::game::village::construction::preview;
    use aoe_core::{PlayerId, ScreenPoint, Tick, TileCoord, TileRect, WorldPosition};
    use aoe_protocol::{Age, BuildingKind, FogState, GameplayPlayerState, Stockpile};

    let scene = contact_scene();
    let mut client = client_with_backend(&scene, Some("canvas")).await;
    let id = EntityId(1);
    let builder = client.units.get_mut(&id).unwrap();
    builder.kind = UnitKind::Villager;
    builder.player = PlayerId(0);
    client.selected.units(vec![id]);
    client.village.players.push(GameplayPlayerState {
        reserve: Default::default(),
        player: PlayerId(0),
        age: Age::Dark,
        researched: 0,
        stockpile: Stockpile {
            wood: 175,
            ..Stockpile::default()
        },
        population_used: 1,
        population_cap: 5,
        recent_deliveries: [0; 4],
        unit_counts: [0; UnitKind::COUNT],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        blocked_research: 0,
        research_discounts: Vec::new(),
        spies: Default::default(),
        market_prices: Default::default(),
    });
    client.fog.apply(FogState {
        revision: 1,
        tick: Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    client.village.placement = Some(BuildingKind::Barracks);
    client.pointer = Some(ScreenPoint { x: 256.0, y: 256.0 });

    let mut ghosts = Vec::new();
    preview::show(&client, &mut ghosts);
    assert_eq!(ghosts.len(), 1);
    let clear = ghosts.pop().unwrap();
    assert_eq!(clear.visual, clear.visual.with_ghost(true));
    let interior = TileCoord::new(
        clear.position[0].floor() as i32,
        clear.position[1].floor() as i32,
    );
    let revision = client.revision;
    relics::sync(
        &mut client,
        RelicView {
            revision,
            ground: vec![GroundRelic {
                id: EntityId(20),
                position: WorldPosition::from_tile_center(interior).unwrap(),
            }],
            ..RelicView::default()
        },
    );
    preview::show(&client, &mut ghosts);
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0].visual, clear.visual.with_ghost(false));
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn fogged_sightings_draw_at_the_last_visible_position_without_targeting() {
    use aoe_core::{Tick, TileRect, WorldPosition};
    use aoe_protocol::{AnimalKind, AnimalState, AnimalTask, FogState};

    let scene = contact_scene();
    let mut client = client_with_backend(&scene, Some("canvas")).await;
    client.revision = 7;
    let tile = aoe_core::TileCoord::new(283, 602);
    let at = WorldPosition::from_tile_center(tile).unwrap();
    let animal = AnimalState {
        id: EntityId(22),
        kind: AnimalKind::Deer,
        owner: None,
        hp: 5,
        position: at,
        task: AnimalTask::Fleeing,
        food_remaining: 140,
        target: None,
        facing: 4,
        moving: true,
        death_tick: None,
    };
    let relic = GroundRelic {
        id: EntityId(23),
        position: at,
    };
    let revision = client.revision;
    for (state, seen, expected) in [(2, true, 2), (1, false, 2), (2, false, 0), (1, false, 0)] {
        assert!(client.fog.apply(FogState {
            revision,
            tick: Tick(1),
            region: TileRect::from_xywh(tile.x, tile.y, 1, 1),
            tiles: vec![state],
            overview: Vec::new(),
            disabled: false,
        }));
        client
            .village
            .remember_animals(if seen { vec![animal] } else { Vec::new() });
        let village = &mut client.village;
        village
            .animal_sightings
            .refute(&client.fog, revision, &village.animals);
        relics::sync(
            &mut client,
            RelicView {
                revision,
                ground: if seen { vec![relic] } else { Vec::new() },
                ..RelicView::default()
            },
        );
        let actual: Vec<_> = super::units(&client, &scene)
            .into_iter()
            .filter(|u| u.id == animal.id || u.id == relic.id)
            .collect();
        assert_eq!(actual.len(), expected);
        assert!(actual.iter().all(|u| u.position == at.as_tiles()));
        if state == 1 && !seen {
            assert!(relics::ground(&client).is_empty());
            assert!(client.village.animals.is_empty());
        }
    }
    let final_units = super::units(&client, &scene);
    assert!(
        !final_units
            .iter()
            .any(|u| u.id == animal.id || u.id == relic.id)
    );
    client.canvas.remove();
}
