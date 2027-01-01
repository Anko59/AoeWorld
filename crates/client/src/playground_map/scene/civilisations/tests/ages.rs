use super::*;
use aoe_assets::catalog::civilisations::BuildingArt;
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_protocol::{Age, ConstructionState};
use aoe_simulation::BuildingKind as Kind;
use aoe_simulation::civilisation::{BuildingBinding, CivilisationRules};

#[wasm_bindgen_test]
async fn standard_roster_portraits_never_override_a_buildings_age() {
    let scene = super::super::super::review_tests::contact_scene();
    let client = super::super::super::review_tests::client(&scene).await;
    let owner = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    let harbour = Kind::from_imported_slot(0).unwrap();
    let fortress = Kind::from_imported_slot(1).unwrap();
    for (kind, native_id) in [(harbour, 3201), (fortress, 3202)] {
        rules.add_imported_building(
            kind,
            aoe_simulation::civilisation::ImportedBuilding {
                native_id,
                name: format!("Site {native_id}"),
                age: aoe_simulation::Age::Castle,
                baseline: aoe_simulation::civilisation::BuildingBaseline {
                    cost: aoe_simulation::Stockpile::default(),
                    seconds: 35,
                    hp: 100,
                    los: 10,
                    footprint: [3, 3],
                    melee_armour: 0,
                    pierce_armour: 7,
                    attack: None,
                },
                required: None,
                population_support: 0,
                garrison: 0,
                accepts: [false; 4],
                shoreline: kind == harbour,
                projectile: None,
            },
        );
    }
    rules.bind_building(
        Kind::Dock,
        BuildingBinding {
            required: None,
            native_id: 45,
            name: "Dock".into(),
            button: 5,
        },
    );
    let tech = aoe_simulation::Tech::CastleAge;
    rules.add_building_upgrade(aoe_simulation::civilisation::BuildingUpgrade {
        from: Kind::Dock,
        to: harbour,
        tech,
    });
    let upgraded = rules.current_building(Kind::Dock, tech.bit());
    assert_eq!(upgraded, harbour);
    let cases = [
        (Kind::House, [70, 463, 464, 465]),
        (Kind::TownCenter, [109, 71, 141, 142]),
        (upgraded, [3201; 4]),
        (fortress, [3202; 4]),
    ];
    for (kind, ids) in cases {
        rules.bind_building(
            kind,
            BuildingBinding {
                required: None,
                native_id: ids[0],
                name: format!("Site {}", ids[0]),
                button: 1,
            },
        );
    }
    let roster = crate::building_ui::content::fixture_roster(owner, [(owner, rules)]);
    let mut rows = CivilisationArt::default();
    for (kind, ids) in cases {
        assert_eq!(roster.building(owner, kind).unwrap().native_id, ids[0]);
        for id in ids.into_iter().collect::<std::collections::BTreeSet<_>>() {
            let clip = rows.animations.len() as u16;
            rows.animations.push(NativeAnimation {
                id,
                frames: 1,
                source_frames: 1,
                rows: 1,
                frame_seconds: 0.0,
                replay_seconds: 0.0,
                scale: 1,
            });
            rows.buildings.push(BuildingArt {
                civ: 1,
                id,
                idle: Some(clip),
                open: None,
                construction: None,
                death: None,
                rubble: Some(clip),
                garrison: None,
                damaged: Vec::new(),
            });
        }
    }
    rows.buildings.sort_by_key(|row| row.id);
    let rows = std::rc::Rc::new(rows);
    let old_art = crate::game_assets::replace_civilisation_art(Some(rows.clone()));
    let old_roster = crate::building_ui::content::replace_native_roster(Some(roster));
    let mut checks = Vec::new();
    for (code, ids) in cases {
        let kind = BuildingKind::from_code(code as u8).unwrap();
        for (age, id) in [Age::Dark, Age::Feudal, Age::Castle, Age::Imperial]
            .into_iter()
            .zip(ids)
        {
            let state = GameplayBuildingState {
                id: EntityId(22),
                player: owner,
                kind,
                age,
                footprint: TileRect::from_xywh(282, 603, 4, 4),
                construction: ConstructionState::Complete,
                progress_permille: 1000,
                hp: 100,
                max_hp: 100,
                los: 1,
                food_remaining: None,
                production_queue: Vec::new(),
                last_hit: None,
                flags: Default::default(),
                rally_point: None,
                farm_reseeds: 0,
                upkeep: None,
                garrison: Vec::new(),
                bridge_span: None,
            };
            let body = SceneUnit {
                kind: super::super::super::standing_building_kind(&state),
                id: state.id,
                position: [284.0, 605.0],
                visual: aoe_rendering::SceneUnitVisual::new(false),
                facing: 0,
                elevation_meters: 0.0,
            };
            let clip = rows
                .buildings
                .iter()
                .find(|r| r.id == id)
                .unwrap()
                .idle
                .unwrap();
            let key = crate::game_assets::civilisation_thumbnail_key(clip);
            let slot = civilisation_animation(&rows, clip).unwrap().0;
            let expected = SceneUnitKind::imported_actor(slot, false, true);
            let mut standing = vec![];
            let mut fallen = vec![];
            append_building(&client, &state, body, false, &mut standing);
            append_building(&client, &state, body, true, &mut fallen);
            checks.push((
                kind,
                age,
                [
                    far_building_key(&state) == key,
                    building_picture(owner, kind, age, [4, 4], false) == key,
                    preview_building(&client, owner, kind, body).map(|v| v.kind) == expected,
                    standing.first().map(|v| v.kind) == expected,
                    fallen.first().map(|v| v.kind)
                        == SceneUnitKind::imported_actor(slot, true, true),
                ],
            ));
        }
    }
    crate::game_assets::replace_civilisation_art(old_art);
    crate::building_ui::content::replace_native_roster(old_roster);
    client.canvas.remove();
    for (kind, age, checks) in checks {
        assert_eq!(
            checks, [true; 5],
            "{kind:?} {age:?}: far, plan, preview, standing, rubble"
        );
    }
}
