use super::*;
use aoe_core::PlayerId;
use aoe_simulation::{BrowserContent, Tech, UnitKind};
use serde_json::json;

#[tokio::test]
async fn skirmish_validates_and_applies_both_seats_before_village_placement() {
    let mut state = state(None);
    state.ai_runtime = crate::AiRuntime::Rust;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("civilisations.json");
    let civ = |id, name, hp, loom| {
        json!({
            "id": id, "name": name, "era": "base", "emblem": format!("{}.png", "a".repeat(64)),
            "description": "Invented bonus", "starting_scout_id": null,
            "passive": [], "team": [], "age_resources": [[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]],
            "tree": [
                {"id": 448, "name": "Scout", "kind": "unit", "available": true},
                {"id": 22, "name": "Loom", "kind": "tech", "available": loom}
            ],
            "objects": {
                "448": {
                    "unit_class": 12, "hp": hp, "los_hundredths": 600, "footprint_hundredths": [50, 50],
                    "garrison": 0, "housing": 0, "enabled": true, "death_millis": null, "speed_hundredths": 134, "cost": {"food": 80, "wood": 0, "stone": 0, "gold": 0},
                    "locations": [], "required_tech": null, "combat": null
                }
            },
            "research": {}
        })
    };
    let pack = json!({
        "dat_blake3": "b".repeat(64),
        "civilisations": [civ(2, "Northlanders", 61, true), civ(4, "Riverfolk", 47, false)]
    });
    std::fs::write(&path, serde_json::to_vec(&pack).unwrap()).unwrap();
    Arc::get_mut(&mut state.skirmish).unwrap().catalog =
        Some(crate::civilisations::Catalog::load(&path).unwrap());
    let hash = small_map(&state).await;
    let headers = controller(&state).await;
    let request = |civilisations| {
        Json(StartRequest {
            map_hash: hash.clone(),
            opponents: 1,
            civilisations: Some(civilisations),
            ..StartRequest::default()
        })
    };
    let result = start(
        State(state.clone()),
        headers.clone(),
        request(vec![Some(9), Some(4)]),
    )
    .await;
    assert_eq!(result.unwrap_err().0, StatusCode::BAD_REQUEST);
    assert_eq!(status(&state).await.phase, Phase::Idle);
    let (accepted, _) = start(
        State(state.clone()),
        headers,
        request(vec![Some(2), Some(4)]),
    )
    .await
    .unwrap();
    assert_eq!(accepted, StatusCode::ACCEPTED);
    until(&state, Phase::Ready).await;
    let service = state.gameplay.read().await.clone();
    let world = service.world.read().await;
    for (index, (expected_id, expected_hp, expected_loom)) in
        [(2, 61, true), (4, 47, false)].into_iter().enumerate()
    {
        let player = PlayerId(index as u16);
        let profile = world.civilisation_rules(player).unwrap();
        assert_eq!(profile.id(), expected_id);
        assert_eq!(profile.tech_available(Tech::Loom), expected_loom);
        let rules =
            BrowserContent::decode(&aoe_simulation::browser_content_for(Some(profile))).unwrap();
        assert_eq!(rules.techs[Tech::Loom as usize].available, expected_loom);
        assert_eq!(rules.units[UnitKind::Scout as usize].combat.hp, expected_hp);
        let scout = world.unit(service.slots[index].primary_unit_id).unwrap();
        assert_eq!(scout.player, player);
        assert_eq!(scout.hp, expected_hp);
    }
}
