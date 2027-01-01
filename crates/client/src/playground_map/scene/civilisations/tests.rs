use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn native_foundations_advance_through_static_construction_rows() {
    let clip = NativeAnimation {
        id: 1,
        frames: 1,
        source_frames: 1,
        rows: 3,
        frame_seconds: 0.0,
        replay_seconds: 0.0,
        scale: 1,
    };
    for (progress, expected) in [(0, 0), (333, 0), (334, 1), (666, 1), (667, 2), (999, 2)] {
        let packed = construction_frame(clip, progress);
        assert_eq!((packed & 15) * 3 / 16, expected);
        assert_eq!(packed >> 4, 0);
    }
    let timed = NativeAnimation {
        rows: 1,
        frames: 6,
        frame_seconds: 0.1,
        ..clip
    };
    assert_eq!(construction_frame(timed, 500), 3 << 4);
}

fn roster(civ: u16) -> std::sync::Arc<aoe_simulation::civilisation::NativeBrowserContent> {
    use aoe_core::PlayerId;
    use aoe_simulation::civilisation::CivilisationRules;

    let owner = PlayerId(0);
    crate::building_ui::content::fixture_roster(owner, [(owner, CivilisationRules::new(civ))])
}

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
    assert_eq!(projectile_phase(arrow, 0.0, 0.0), 5);
    assert_eq!(projectile_phase(arrow, 0.4, 0.0), 5);
    assert_eq!(
        projectile_phase(
            NativeAnimation {
                frames: 1,
                source_frames: 1,
                ..arrow
            },
            0.4,
            1.0,
        ),
        0
    );
    assert_eq!(
        projectile_phase(
            NativeAnimation {
                frame_seconds: 0.125,
                ..arrow
            },
            0.4,
            1.0,
        ),
        3
    );
}

#[wasm_bindgen_test]
fn managers_use_the_art_of_their_civilisation_and_keep_stock_art_without_it() {
    use aoe_assets::catalog::civilisations::UnitArt;
    use aoe_protocol::UnitKind;
    let row = |civ, id, idle| UnitArt {
        civ,
        id,
        idle: Some(idle),
        moving: None,
        working: None,
        attack: None,
        death: None,
        decay: None,
    };
    // Civilisation 6 (Japanese) has its king, merchant, envoy and two heroes,
    // civilisation 1 (Britons) only a monk.
    let rows = CivilisationArt {
        units: vec![
            row(1, 125, 5),
            row(6, 434, 10),
            row(6, 1178, 11),
            row(6, 1186, 13),
            row(6, 1572, 12),
            row(6, 2040, 14),
        ],
        ..Default::default()
    };
    let idle = |civ, kind| {
        let name = if civ == 6 { "Japanese" } else { "Britons" };
        manager_art(&rows, civ, name, kind).map(|art| art.idle)
    };
    assert_eq!(idle(6, UnitKind::Governor), Some(Some(10)));
    assert_eq!(idle(6, UnitKind::Steward), Some(Some(12)));
    assert_eq!(idle(6, UnitKind::Captain), Some(Some(11)));
    assert_eq!(idle(6, UnitKind::Vassal), Some(Some(14)));
    assert_eq!(idle(1, UnitKind::Abbot), Some(Some(5)));
    // No art for the role, the civilisation or the kind: the stock pose stays.
    assert_eq!(idle(6, UnitKind::Admiral), None);
    assert_eq!(idle(1, UnitKind::Governor), None);
    assert_eq!(idle(1, UnitKind::Captain), None);
    assert_eq!(idle(1, UnitKind::Ranger), None);
    assert_eq!(idle(6, UnitKind::Ranger), Some(Some(13)));
    assert_eq!(idle(6, UnitKind::Villager), None);
    // A roster that has not loaded names no civilisation: only the shared figures.
    assert!(manager_art(&rows, 6, "", UnitKind::Captain).is_none());
    assert!(manager_art(&rows, 6, "", UnitKind::Governor).is_some());
}

#[wasm_bindgen_test]
fn the_art_importer_knows_every_unit_a_manager_is_drawn_with() {
    let listed = aoe_assets::de::civilisations::MANAGER_ART_UNITS;
    for (civ, _, _) in aoe_core::CIV_TITLES {
        for role in aoe_core::TITLE_ROLES {
            if let Some(unit) = aoe_core::manager_art_unit(civ, role) {
                assert!(
                    listed.iter().any(|&id| i32::from(id) == i32::from(unit)),
                    "{civ} {role}: {unit}"
                );
            }
        }
    }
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
        reserve: Default::default(),
        player: PlayerId(0),
        age: Age::Feudal,
        researched: 0,
        stockpile: Stockpile::default(),
        population_used: 0,
        population_cap: 0,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::COUNT],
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
    client.village.placement = Some(BuildingKind::House);
    client.pointer = Some(ScreenPoint { x: 256.0, y: 256.0 });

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
            crate::playground::game::village::construction::preview::show(&client, &mut units);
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
        reserve: Default::default(),
        player: PlayerId(0),
        age: Age::Feudal,
        researched: 0,
        stockpile: Stockpile::default(),
        population_used: 0,
        population_cap: 0,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::COUNT],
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
        upkeep: None,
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
        governor: None,
    });
    assert!(hud(&client, &castle), "the owner sees its garrison");
    castle.player = PlayerId(1);
    assert!(!hud(&client, &castle), "unseen enemy occupants stay hidden");
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn wall_segments_keep_their_native_direction_with_a_civilisation_roster() {
    use aoe_assets::catalog::civilisations::BuildingArt;
    use aoe_core::{EntityId, PlayerId, TileRect};
    use aoe_protocol::{Age, BuildingKind, ConstructionState};

    let scene = super::super::review_tests::contact_scene();
    let mut client = super::super::review_tests::client(&scene).await;
    client.units.clear();
    let previous_roster = crate::building_ui::content::replace_native_roster(Some(roster(1)));
    let previous_art =
        crate::game_assets::replace_civilisation_art(Some(std::rc::Rc::new(CivilisationArt {
            buildings: [72, 117]
                .map(|id| BuildingArt {
                    civ: 1,
                    id,
                    idle: Some(0),
                    open: None,
                    construction: None,
                    death: None,
                    rubble: None,
                    garrison: None,
                    damaged: Vec::new(),
                })
                .to_vec(),
            animations: vec![NativeAnimation {
                id: 100,
                frames: 1,
                source_frames: 1,
                rows: 5,
                frame_seconds: 0.0,
                replay_seconds: 0.0,
                scale: 1,
            }],
            ..Default::default()
        })));

    let mut observed = Vec::new();
    for (kind, scene_kind) in [
        (BuildingKind::PalisadeWall, SceneUnitKind::PalisadeWall),
        (BuildingKind::StoneWall, SceneUnitKind::StoneWall),
    ] {
        for (dx, dy, facing) in [(0, 1, 0), (1, 0, 1), (1, -1, 3), (1, 1, 4)] {
            let buildings = [-1, 0, 1]
                .into_iter()
                .enumerate()
                .map(|(index, offset)| GameplayBuildingState {
                    id: EntityId(index as u32 + 10),
                    player: PlayerId(0),
                    kind,
                    footprint: TileRect::from_xywh(282 + dx * offset, 603 + dy * offset, 1, 1),
                    construction: ConstructionState::Complete,
                    progress_permille: 1000,
                    hp: 100,
                    max_hp: 100,
                    los: 1,
                    food_remaining: None,
                    production_queue: Vec::new(),
                    last_hit: None,
                    age: Age::Castle,
                    flags: Default::default(),
                    rally_point: None,
                    farm_reseeds: 0,
                    upkeep: None,
                    garrison: Vec::new(),
                    bridge_span: None,
                })
                .collect();
            super::super::replace_buildings(&mut client, buildings);
            let actual: Vec<_> = super::super::units(&client, &scene)
                .into_iter()
                .filter(|wall| (10..13).contains(&wall.id.0))
                .map(|wall| (wall.kind, wall.facing))
                .collect();
            observed.push((kind, [dx, dy], actual, (scene_kind, facing)));
        }
    }
    crate::game_assets::replace_civilisation_art(previous_art);
    crate::building_ui::content::replace_native_roster(previous_roster);
    client.canvas.remove();

    for (kind, direction, actual, expected) in observed {
        // The piece in the middle follows the line; both ends are corner posts.
        let post = (expected.0, 2);
        assert_eq!(
            actual,
            [post, expected, post],
            "{kind:?} in direction {direction:?}"
        );
    }
}

#[path = "tests/ages.rs"]
mod ages;
#[path = "tests/stagger.rs"]
mod stagger;

#[wasm_bindgen_test]
fn chemistry_selects_the_alternate_only_for_upgraded_projectiles() {
    use aoe_assets::catalog::civilisations::ProjectileArt;
    let clip = NativeAnimation {
        id: 1,
        frames: 9,
        source_frames: 9,
        rows: 16,
        frame_seconds: 0.0,
        replay_seconds: 0.0,
        scale: 1,
    };
    let mut art = CivilisationArt {
        animations: vec![
            clip,
            NativeAnimation {
                id: 2,
                frame_seconds: 0.125,
                ..clip
            },
        ],
        projectiles: vec![ProjectileArt {
            id: 3,
            art: 0,
            chemistry: Some(1),
            arc: 0.125,
        }],
        ..Default::default()
    };
    let (plain, _, arc, upgraded) = projectile(&art, 3, false).unwrap();
    assert!(!upgraded);
    let (burning, fire, fire_arc, upgraded) = projectile(&art, 3, true).unwrap();
    assert!(upgraded);
    assert_ne!(plain, burning);
    assert_eq!(fire.id, 2);
    assert_eq!(projectile_phase(fire, 0.5, 0.0), 4);
    assert_eq!(arc, fire_arc);
    assert!(projectile_phase(fire, 0.2, 1.0) < projectile_phase(fire, 0.2, -1.0));
    art.projectiles[0].chemistry = None;
    assert_eq!(projectile(&art, 3, true).unwrap().0, plain);
    assert!(projectile(&art, 4, true).is_none());
}
