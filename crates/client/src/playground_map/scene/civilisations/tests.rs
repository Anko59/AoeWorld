use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn owner_review_untimed_native_arrows_use_level_pitch() {
    let arrow = NativeAnimation {
        id: 3378,
        frames: 11,
        source_frames: 11,
        rows: 16,
        frame_seconds: 0.0,
        replay_seconds: 0.0,
        scale: 1,
    };
    assert_eq!(projectile_phase(arrow, 0.0), 5);
    assert_eq!(projectile_phase(arrow, 0.4), 5);
    assert_eq!(
        projectile_phase(
            NativeAnimation {
                frames: 1,
                source_frames: 1,
                ..arrow
            },
            0.4
        ),
        0
    );
    assert_eq!(
        projectile_phase(
            NativeAnimation {
                frame_seconds: 0.125,
                ..arrow
            },
            0.4
        ),
        3
    );
}

#[wasm_bindgen_test]
fn owner_review_stock_buildings_use_the_owner_architecture_and_age() {
    use aoe_assets::catalog::civilisations::BuildingArt;
    let row = |civ, id, clip| BuildingArt {
        civ,
        id,
        idle: Some(clip),
        open: None,
        construction: None,
        death: None,
        rubble: None,
        garrison: None,
        damaged: Vec::new(),
    };
    let catalogue = CivilisationArt {
        buildings: vec![
            row(1, 463, 10),
            row(1, 464, 11),
            row(12, 463, 20),
            row(12, 464, 21),
        ],
        ..Default::default()
    };
    for (civ, id, expected) in [(1, 463, 10), (1, 464, 11), (12, 463, 20), (12, 464, 21)] {
        let index = building_binding(&catalogue, Some(civ), None, Some(id)).unwrap();
        assert_eq!(catalogue.buildings[index].idle, Some(expected));
    }
    assert!(building_binding(&catalogue, Some(42), None, Some(463)).is_none());
}

#[wasm_bindgen_test]
async fn placement_uses_the_players_age_and_architecture() {
    use aoe_assets::catalog::civilisations::BuildingArt;
    use aoe_core::{PlayerId, ScreenPoint};
    use aoe_protocol::{Age, BuildingKind, GameplayPlayerState, Stockpile};

    let scene = super::super::review_tests::contact_scene();
    let mut client = super::super::review_tests::client(&scene).await;
    client.units.values_mut().next().unwrap().player = PlayerId(0);
    client.village.players.push(GameplayPlayerState {
        player: PlayerId(0),
        age: Age::Feudal,
        researched: 0,
        stockpile: Stockpile::default(),
        population_used: 0,
        population_cap: 0,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::ALL.len()],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        market_prices: Default::default(),
    });
    client.village.placement = Some(BuildingKind::House);
    client.pointer = Some(ScreenPoint { x: 256.0, y: 256.0 });

    let roster = |civ: u16| {
        // One owner seat and its civilisation, with five empty imported lists.
        let bytes = [civ, 1, 0, civ, 1, civ, 0, 0, 0, 0, 0].map(u16::to_le_bytes);
        std::sync::Arc::new(
            aoe_simulation::civilisation::NativeBrowserContent::decode(bytes.as_flattened())
                .unwrap(),
        )
    };
    let id = SceneUnitKind::building(crate::building_ui::age_sprite_slot(
        BuildingKind::House,
        1000,
        false,
        Age::Feudal,
    ) as u8)
    .building_id()
    .unwrap() as u16;
    let road = SceneUnitKind::building(crate::building_ui::age_sprite_slot(
        BuildingKind::Road,
        1000,
        false,
        Age::Feudal,
    ) as u8);
    let mut stocks = [id, road.building_id().unwrap() as u16];
    stocks.sort_unstable();
    let art = std::rc::Rc::new(CivilisationArt {
        buildings: (1..=2)
            .flat_map(|civ| {
                stocks.map(move |id| BuildingArt {
                    civ,
                    id,
                    idle: Some(civ - 1),
                    open: None,
                    construction: None,
                    death: None,
                    rubble: None,
                    garrison: None,
                    damaged: Vec::new(),
                })
            })
            .collect(),
        animations: vec![
            NativeAnimation {
                id: 100,
                frames: 1,
                source_frames: 1,
                rows: 1,
                frame_seconds: 0.0,
                replay_seconds: 0.0,
                scale: 1,
            };
            2
        ],
        ..Default::default()
    });
    let previous_art = crate::game_assets::replace_civilisation_art(Some(art.clone()));
    let previous_roster = crate::building_ui::content::replace_native_roster(None);
    let mut previews = Vec::new();
    for civ in 1..=2 {
        crate::building_ui::content::replace_native_roster(Some(roster(civ)));
        for kind in [BuildingKind::House, BuildingKind::Road] {
            client.village.placement = Some(kind);
            let mut units = Vec::new();
            crate::playground::game::village::building_panel::preview(&client, &mut units);
            previews.push(units.into_iter().map(|u| u.kind).collect::<Vec<_>>());
        }
    }
    crate::game_assets::replace_civilisation_art(previous_art);
    crate::building_ui::content::replace_native_roster(previous_roster);
    client.canvas.remove();

    for (index, preview) in previews.chunks_exact(2).enumerate() {
        let (slot, _) = civilisation_animation(&art, index as u16).unwrap();
        assert_eq!(
            preview[0],
            [SceneUnitKind::imported_actor(slot, false, true).unwrap()]
        );
        assert_eq!(preview[1], [road]);
    }
}

#[wasm_bindgen_test]
async fn garrison_flags_stand_only_over_buildings_with_visible_occupants() {
    use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
    use aoe_protocol::{
        Age, BuildingKind, ConstructionState, GameplayPlayerState, GarrisonUnitState, Stockpile,
        UnitKind,
    };
    let scene = super::super::review_tests::contact_scene();
    let mut client = super::super::review_tests::client(&scene).await;
    client.units.values_mut().next().unwrap().player = PlayerId(0);
    client.village.players.push(GameplayPlayerState {
        player: PlayerId(0),
        age: Age::Feudal,
        researched: 0,
        stockpile: Stockpile::default(),
        population_used: 0,
        population_cap: 0,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::ALL.len()],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        market_prices: Default::default(),
    });
    let mut castle = GameplayBuildingState {
        id: EntityId(1),
        player: PlayerId(0),
        kind: BuildingKind::TownCenter,
        footprint: TileRect {
            min: TileCoord::new(0, 0),
            max: TileCoord::new(4, 4),
        },
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 2400,
        max_hp: 2400,
        los: 8,
        food_remaining: None,
        production_queue: vec![],
        last_hit: None,
        age: Age::Feudal,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        garrison: Vec::new(),
        bridge_span: None,
    };
    let hud = crate::playground::game::village::hud::flagged;
    assert!(!hud(&client, &castle), "an empty building raises no flag");
    castle.garrison.push(GarrisonUnitState {
        id: EntityId(2),
        kind: UnitKind::Militia,
        hp: 20,
        max_hp: 40,
        steward: None,
        vassal: None,
    });
    assert!(hud(&client, &castle), "the owner sees its garrison");
    castle.player = PlayerId(1);
    assert!(!hud(&client, &castle), "unseen enemy occupants stay hidden");
    client.canvas.remove();
}
