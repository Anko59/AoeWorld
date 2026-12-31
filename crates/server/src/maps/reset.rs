//! Local scenario reset adapters.
use super::*;

#[derive(serde::Deserialize)]
pub(crate) struct ResetOptions {
    scenario: Option<String>,
    stage: Option<usize>,
    realtime: Option<bool>,
}

async fn persist_reset_package(
    state: &AppState,
    package: &MapPackage,
    elevation: Vec<aoe_map::ElevationPage>,
    water: Vec<aoe_map::WaterPage>,
) -> Result<(), StatusCode> {
    let package = package.clone();
    let directory = state.map_package_directory.clone();
    prepare_inline_package(state, move |cancelled| {
        crate::map_store::persist_prepared_cancelled(
            directory.as_deref(),
            &package,
            &elevation,
            &water,
            &[],
            &[],
            cancelled,
        )
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|(status, _)| {
        if status == StatusCode::SERVICE_UNAVAILABLE {
            status
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    })
}

pub(crate) async fn reset(
    State(state): State<AppState>,
    Query(options): Query<ResetOptions>,
) -> StatusCode {
    let service = match options.scenario.as_deref() {
        Some(name @ ("diplomacy" | "diplomacy-pair")) => {
            match GameplayService::diplomacy_demo(
                state.diagnostic_scenario.seed,
                name == "diplomacy-pair",
            ) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some("first-meeting") => {
            match GameplayService::first_meeting_demo(state.diagnostic_scenario.seed) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some("diplomacy-conquest") => {
            match GameplayService::diplomacy_conquest_demo(state.diagnostic_scenario.seed) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some("ai-raid") => match GameplayService::ai_raid_demo(state.diagnostic_scenario.seed) {
            Ok(service) => service,
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
        },
        Some("relics") => {
            let Ok((world, monk)) =
                aoe_simulation::GameWorld::relic_demo(state.diagnostic_scenario.seed)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR;
            };
            GameplayService::from_world(world, monk, None, None)
        }
        Some("combat-statistics") => {
            match GameplayService::combat_statistics_demo(state.diagnostic_scenario.seed) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some("combat-statistics-projectile") => {
            match GameplayService::combat_statistics_projectile_demo(state.diagnostic_scenario.seed)
            {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some("defensive-volley") => {
            match GameplayService::volley_demo(state.diagnostic_scenario.seed) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        None => GameplayService::new(state.diagnostic_scenario.seed),
        Some(
            name @ ("behaviour-tc"
            | "behaviour-wolf"
            | "behaviour-deer"
            | "behaviour-hunt"
            | "behaviour-camps"
            | "behaviour-bridge"
            | "regrowth"
            | "behaviour-hunt-group"
            | "behaviour-build-near"),
        ) => {
            use aoe_simulation::BehaviourScene;
            let scene = match name {
                "behaviour-tc" => BehaviourScene::TownCenter,
                "behaviour-wolf" => BehaviourScene::Wolf,
                "behaviour-deer" => BehaviourScene::Deer,
                "behaviour-hunt" => BehaviourScene::Hunt,
                "behaviour-bridge" => BehaviourScene::Bridge,
                "regrowth" => BehaviourScene::Regrowth(crate::Config::sim_hz_from_env()),
                "behaviour-hunt-group" => BehaviourScene::HuntGroup,
                "behaviour-build-near" => BehaviourScene::BuildNear,
                _ => BehaviourScene::Camps,
            };
            let Ok((package, elevation, water)) = aoe_simulation::GameWorld::behaviour_environment(
                state.diagnostic_scenario.seed,
                scene,
            ) else {
                return StatusCode::INTERNAL_SERVER_ERROR;
            };
            if let Err(status) = persist_reset_package(&state, &package, elevation, water).await {
                return status;
            }
            state
                .map_packages
                .write()
                .await
                .insert(package.content_hash_hex(), package);
            match GameplayService::behaviour_demo(state.diagnostic_scenario.seed, scene) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some(name @ ("naval-battle" | "navy-offices" | "content-roster")) => {
            let seed = state.diagnostic_scenario.seed;
            let Ok((package, elevation, water)) =
                aoe_simulation::GameWorld::naval_battle_environment(seed)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR;
            };
            let roster = if name == "content-roster" {
                let Ok(world) = aoe_simulation::GameWorld::from_prepared_map(
                    package.clone(),
                    elevation.clone(),
                    water.clone(),
                    Vec::new(),
                    Vec::new(),
                ) else {
                    return StatusCode::INTERNAL_SERVER_ERROR;
                };
                let mut world = world.without_loose_rocks();
                let Ok(primary) = world.prepare_content_roster(
                    options.stage.unwrap_or_default(),
                    options.realtime.unwrap_or_default(),
                ) else {
                    return StatusCode::BAD_REQUEST;
                };
                Some(GameplayService::from_world(
                    world,
                    primary,
                    Some(package.content_hash),
                    Some(crate::gameplay_map::map_metadata(&package)),
                ))
            } else {
                None
            };
            if let Err(status) = persist_reset_package(&state, &package, elevation, water).await {
                return status;
            }
            state
                .map_packages
                .write()
                .await
                .insert(package.content_hash_hex(), package);
            if let Some(roster) = roster {
                roster
            } else if name == "navy-offices" {
                match GameplayService::navy_offices_demo(seed) {
                    Ok(service) => service,
                    Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
                }
            } else {
                match GameplayService::naval_battle_demo(seed) {
                    Ok(service) => service,
                    Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
                }
            }
        }
        Some("movement-lane") => {
            match GameplayService::movement_lane_demo(state.diagnostic_scenario.seed) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some(name @ ("movement-first-sight" | "movement-retained-target")) => {
            match GameplayService::movement_recovery_demo(
                state.diagnostic_scenario.seed,
                name == "movement-retained-target",
            ) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some("vassal-river") => {
            let active = state.gameplay.read().await.clone();
            match active.prepare_vassal_river_demo().await {
                Ok(service) => service,
                Err(reason) => {
                    tracing::warn!(%reason, "vassal river setup failed");
                    return StatusCode::BAD_REQUEST;
                }
            }
        }
        Some(name @ ("captain-river" | "engineers-river")) => {
            let with_engineer = name == "engineers-river";
            let active = state.gameplay.read().await.clone();
            match active.prepare_captain_river_demo(with_engineer).await {
                Ok(service) => service,
                Err(reason) => {
                    tracing::warn!(%reason, "source river recording setup failed");
                    return StatusCode::BAD_REQUEST;
                }
            }
        }
        Some(
            name @ ("roads"
            | "vassal-defense"
            | "province-works"
            | "feudal-economy"
            | "steward-economy"
            | "steward-territory"
            | "steward-farming"
            | "steward-kingdom"
            | "feudal-military"
            | "food-upkeep"
            | "spies"
            | "general-armies"
            | "captain-army"
            | "captain-appearance"
            | "imperial-army"
            | "trade-wonder"
            | "steward-fishing"
            | "steward-throughput"
            | "steward-stability"
            | "steward-clearings"
            | "steward-spent-fishery"
            | "walk-crowd"
            | "selection-orders"
            | "army-orders"),
        ) => {
            let constructor = match name {
                "roads" => GameplayService::roads_demo,
                "vassal-defense" => GameplayService::vassal_defense_demo,
                "province-works" => GameplayService::province_works_demo,
                "feudal-economy" => GameplayService::feudal_demo,
                "steward-economy" => GameplayService::steward_demo,
                "steward-territory" => GameplayService::steward_territory_demo,
                "steward-farming" => GameplayService::steward_farming_demo,
                "steward-kingdom" => GameplayService::steward_kingdom_demo,
                "steward-stability" => GameplayService::steward_stability_demo,
                "steward-fishing" => GameplayService::steward_fishing_demo,
                "steward-clearings" => GameplayService::steward_clearings_demo,
                "steward-spent-fishery" => GameplayService::steward_spent_fishery_demo,
                "steward-throughput" => GameplayService::steward_throughput_demo,
                "army-orders" => GameplayService::army_orders_demo,
                "walk-crowd" => GameplayService::walk_crowd_demo,
                "selection-orders" => GameplayService::selection_orders_demo,
                "general-armies" => GameplayService::general_demo,
                "captain-army" => GameplayService::captain_demo,
                "spies" => GameplayService::spies_demo,
                "food-upkeep" => GameplayService::food_upkeep_demo,
                "imperial-army" => GameplayService::imperial_demo,
                "trade-wonder" => GameplayService::trade_demo,
                "captain-appearance" => GameplayService::captain_appearance_demo,
                _ => GameplayService::military_demo,
            };
            match constructor(state.diagnostic_scenario.seed) {
                Ok(service) => service,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
            }
        }
        Some(_) => return StatusCode::BAD_REQUEST,
    };
    *state.gameplay.write().await = service;
    state.generation.fetch_add(1, Ordering::SeqCst);
    if matches!(
        options.scenario.as_deref(),
        Some("diplomacy" | "diplomacy-conquest" | "ai-raid")
    ) {
        crate::gameplay_match::play_ai_seats(&state).await;
    }
    StatusCode::NO_CONTENT
}
