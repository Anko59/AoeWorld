//! A save of a game with civilisations holds units only a civilisation has: without the
//! catalogue it is refused plainly, never measured with the general civilisation. Made-up data.
use super::*;
use crate::civilisations::SeatCivilisations;
use crate::{HeadlessMatch, HeadlessPlan, map_store, saved_start::SavedStart};
use aoe_core::WorldPosition;
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use aoe_simulation::{
    Age, UnitKind,
    civilisation::{CivilisationRules, ImportedUnit},
};

#[tokio::test]
async fn a_save_with_civilisation_units_is_refused_plainly_without_the_catalogue() {
    let store = tempfile::tempdir().unwrap();
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    map_store::persist(Some(store.path()), &package).expect("package stored");
    let map_hash = package.content_hash_hex();
    let kind = UnitKind::from_imported_land(0).unwrap();
    let mut combat = *aoe_simulation::unit_combat(UnitKind::Militia);
    combat.kind = kind;
    combat.training = None;
    let mut rules = CivilisationRules::new(7);
    rules.add_imported_unit(ImportedUnit {
        native_id: 3_000,
        name: "Zzqchampion".into(),
        age: Age::Dark,
        combat,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0, 0],
        death_millis: None,
        stat_effects: vec![],
        unit_class: 6,
    });
    let match_rules = MatchRules {
        civilisations: SeatCivilisations {
            chosen: vec![Some(rules), None],
            roster: Vec::new(),
        },
        ..MatchRules::default()
    };
    let (service, _) = GameplayService::from_match_rules(
        package,
        None,
        &[false, false],
        &match_rules,
        &AtomicUsize::new(0),
        &|| false,
    )
    .unwrap();
    let player = service.slots[0].player;
    {
        let mut world = service.world.write().await;
        world.set_civilisation_catalogue([7; 32]);
        let near = world
            .units()
            .find(|unit| unit.player == player)
            .unwrap()
            .position
            .tile_floor();
        (1..12)
            .find_map(|step| {
                let tile = aoe_core::TileCoord::new(near.x + step, near.y + step);
                let position = WorldPosition::from_tile_center(tile).ok()?;
                world.spawn_kind(player, kind, position).ok()
            })
            .expect("room for one more unit");
    }
    let folder = tempfile::tempdir().unwrap();
    let card = service
        .save_game(folder.path().to_owned(), "measured".into())
        .await
        .unwrap();
    assert!(card.civilisations.is_some());
    let save = folder.path().join(format!("{}.save", card.id));

    // There is no measuring such a save with the general civilisation: the unit above has no
    // numbers there, and the restore would refuse the whole save for it. So it says what it needs.
    let error = SavedStart::from_save(&save, store.path(), "x".into())
        .await
        .expect_err("a measurement without the catalogue");
    let error = error.to_string();
    assert!(error.contains("there is no catalogue here"), "{error}");

    // Nor is its stored scene played without that unit, even once a measurement drops the names.
    let mut list = service
        .inspect_scale_world(|world| world.stage_list())
        .await;
    list.civilisations = None;
    let plan = HeadlessPlan {
        package_directory: store.path().to_owned(),
        map_hash,
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: None,
    };
    let error = HeadlessMatch::from_stage(&plan, &list)
        .await
        .err()
        .expect("a civilisation's unit without a civilisation");
    assert!(
        error.to_string().contains("only a civilisation has"),
        "{error}"
    );
}
