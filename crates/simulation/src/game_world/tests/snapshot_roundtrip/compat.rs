//! A change to the snapshot layout without a `WORLD_SNAPSHOT_VERSION` bump fails
//! here, in every pull request, instead of on someone's save later (2026-11-14:
//! #828 added a formation field at version 5 and every existing save stopped
//! loading; nothing noticed).
//!
//! Two checks for the current version, kept in `compat/`:
//! - `v<N>.schema`: a hash of the record definitions in `snapshot/records.rs`
//!   (names, order and types; comments ignored). It catches a layout change even
//!   when old bytes still decode, such as two swapped `u64` fields.
//! - `v<N>.postcard`: a snapshot of a small busy game, which must still decode and
//!   restore. It also catches changes in types defined outside `records.rs` that
//!   break decoding (an enum variant reordered elsewhere can still slip past both).
//!
//! After a bump the test records both files for the new version, removes the old
//! ones (no legacy before v1), and fails once until they are committed. A
//! wire-neutral edit (a rename, a derive, formatting) re-records only the schema
//! at the same version, since every bump makes existing saves unreadable; the
//! committed snapshot must still restore.
use super::*;
use crate::game_world::snapshot::WORLD_SNAPSHOT_VERSION;
use aoe_core::Formation;
use std::path::{Path, PathBuf};

const RECORDS: &str = include_str!("../../snapshot/records.rs");

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/game_world/tests/snapshot_roundtrip/compat")
}

/// The fixture's path from the repository root, as a person runs the test.
fn shown(path: &Path) -> String {
    path.strip_prefix(env!("CARGO_MANIFEST_DIR")).map_or_else(
        |_| path.display().to_string(),
        |p| format!("crates/simulation/{}", p.display()),
    )
}

/// FNV-1a over the record definitions with comments and spacing removed: stable
/// across Rust releases, unlike `DefaultHasher`.
fn schema() -> String {
    let text: String = RECORDS
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}\n")
}

/// A small game with the records a save carries: a village at work, buildings,
/// an army in formation on an attack-move, and a scout with a queued leg.
fn busy() -> GameWorld {
    let (mut world, start) = flat();
    let mut civilisation = crate::civilisation::CivilisationRules::new(9);
    let mut scout = *crate::unit_combat(crate::UnitKind::Scout);
    scout.hp = 53;
    civilisation.set_unit(scout);
    civilisation.set_unit_damage(
        crate::UnitKind::Scout,
        crate::civilisation::NativeDamage {
            blast: crate::civilisation::NativeBlast {
                radius_hundredths: 50,
                damage_hundredths: -500,
                attack_level: 2,
                defence_level: 3,
                friendly_fire_hundredths: 100,
            },
            accuracy: Some(100),
            ..Default::default()
        },
    );
    civilisation.set_tech_available(crate::Tech::TownWatch, false);
    civilisation.set_building_age_hp_factor(crate::BuildingKind::House, 11_000);
    civilisation.set_building_durability(
        crate::BuildingKind::House,
        vec![crate::civilisation::NativeUnitEffect {
            tech: crate::Tech::FeudalAge,
            stat: crate::civilisation::NativeUnitStat::HitPoints,
            change: crate::civilisation::NativeStatChange::Multiply(10_909),
        }],
    );
    civilisation.set_team_creation_factor(
        crate::civilisation::CreationTarget::Unit(crate::UnitKind::Villager),
        8_000,
    );
    civilisation.set_team_creation_factor(
        crate::civilisation::CreationTarget::Site(crate::BuildingKind::TownCenter),
        9_000,
    );
    civilisation.set_creation_effects(
        crate::civilisation::CreationTarget::Site(crate::BuildingKind::TownCenter),
        vec![(None, 9_524), (Some(crate::Tech::FeudalAge), 9_545)],
    );
    civilisation.set_research_cost_factors([10_000, 9_500, 9_000, 8_500]);
    civilisation.set_price_effects(
        crate::civilisation::PriceTarget::Unit(crate::UnitKind::Villager),
        vec![crate::civilisation::NativePriceEffect {
            tech: crate::Tech::Loom,
            resource: Some(aoe_core::ResourceKind::Food),
            change: crate::civilisation::NativeStatChange::Multiply(8_000),
        }],
    );
    // A field added to an imported unit changes the saved rules of every seat.
    let mut lancer = *crate::unit_combat(crate::UnitKind::Knight);
    lancer.kind = crate::UnitKind::from_imported_land(0).unwrap();
    civilisation.add_imported_unit(crate::civilisation::ImportedUnit {
        native_id: 1132,
        name: "Steppe Lancer".into(),
        age: crate::Age::Castle,
        combat: lancer,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0, 0],
        death_millis: None,
        stat_effects: vec![],
        unit_class: 12,
    });
    world
        .set_civilisation_rules(PlayerId(0), civilisation)
        .unwrap();
    world.initialize_village(PlayerId(0), start).unwrap();
    let center = world.buildings().next().unwrap().id;
    world
        .issue_train(PlayerId(0), center, crate::UnitKind::Villager)
        .unwrap();
    world
        .issue_research(PlayerId(0), center, crate::Tech::Loom)
        .unwrap();
    world
        .issue_train(PlayerId(0), center, crate::UnitKind::Villager)
        .unwrap();
    world
        .insert_building(
            PlayerId(1),
            crate::BuildingKind::Market,
            aoe_core::TileRect::from_xywh(start.x + 24, start.y + 16, 4, 4),
            true,
        )
        .unwrap();
    world
        .set_diplomatic_stance(PlayerId(0), PlayerId(1), crate::DiplomaticStance::Ally)
        .unwrap();
    world
        .send_diplomacy(
            PlayerId(0),
            PlayerId(1),
            aoe_core::DiplomacyMessage::RequestTribute {
                resource: aoe_map::ResourceKind::Wood,
                amount: 100,
            },
        )
        .unwrap();
    let at = |dx: i32, dy: i32| {
        aoe_core::WorldPosition::from_tile_center(TileCoord::new(start.x + dx, start.y + dy))
            .unwrap()
    };
    let army: Vec<_> = (0..6)
        .map(|i| {
            world
                .spawn_kind(PlayerId(0), crate::UnitKind::Militia, at(30 + i, 30))
                .unwrap()
        })
        .collect();
    world
        .issue_formation_move(PlayerId(0), &army, Formation::Line, at(44, 30), false, true)
        .unwrap();
    let scout = world
        .spawn_kind(PlayerId(0), crate::UnitKind::Scout, at(30, 36))
        .unwrap();
    world.issue_move(scout, at(40, 36)).unwrap();
    world.issue_queued_move(scout, at(46, 40)).unwrap();
    let captain = world
        .spawn_kind(PlayerId(0), crate::UnitKind::Captain, at(30, 65))
        .unwrap();
    for (goal, queued, attack_move) in [(at(43, 65), false, false), (at(50, 72), true, true)] {
        world
            .issue_player_formation_move(
                PlayerId(0),
                &[captain],
                Formation::Line,
                goal,
                queued,
                attack_move,
            )
            .unwrap();
    }
    let castle = world
        .insert_building(
            PlayerId(0),
            crate::BuildingKind::Castle,
            aoe_core::TileRect::from_xywh(start.x + 18, start.y + 18, 4, 4),
            true,
        )
        .unwrap();
    let vassal = world
        .spawn_kind(PlayerId(0), crate::UnitKind::Vassal, at(17, 20))
        .unwrap();
    // Keep timber for the player-built House while the Vassal starts work.
    world.issue_manager_reserve(PlayerId(0), Some(50)).unwrap();
    world.issue_garrison(PlayerId(0), vassal, castle).unwrap();
    for _ in 0..40 {
        world.advance();
    }
    world
        .issue_vassal_settings(PlayerId(0), vassal, crate::VassalSettings::new(60, 70, 80))
        .unwrap();
    world.set_fog_disabled(true);
    let casualty = world
        .spawn_kind(PlayerId(1), crate::UnitKind::Villager, at(32, 33))
        .unwrap();
    world.signal_allies(PlayerId(0), start).unwrap();
    world
        .set_diplomatic_stance(PlayerId(0), PlayerId(1), aoe_core::DiplomaticStance::Enemy)
        .unwrap();
    world.resolve_hit(
        (army[0], PlayerId(0)),
        casualty,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    world
        .issue_build(
            PlayerId(0),
            &[],
            crate::BuildingKind::House,
            TileCoord::new(start.x + 9, start.y + 9),
            false,
        )
        .unwrap();
    let mut terms = aoe_core::DealTerms {
        truce_seconds: 600,
        stance: Some(aoe_core::DiplomaticStance::Neutral),
        ..Default::default()
    };
    terms.give.domains.push(castle);
    terms.want.resources[2] = 50;
    world
        .deal_order(PlayerId(0), PlayerId(1), aoe_core::DealAction::Offer(terms))
        .unwrap();
    world
}

#[test]
fn the_snapshot_layout_cannot_change_without_a_version_bump() {
    let version = WORLD_SNAPSHOT_VERSION;
    let schema_path = fixtures().join(format!("v{version}.schema"));
    let bytes_path = fixtures().join(format!("v{version}.postcard"));
    if !bytes_path.exists() {
        // A new version: record both files and drop the old ones.
        let previous = std::fs::read(fixtures().join("v102.postcard")).unwrap_or_default();
        std::fs::create_dir_all(fixtures()).unwrap();
        for entry in std::fs::read_dir(fixtures()).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
        let snapshot = busy().snapshot([0; 32]).expect("snapshot");
        std::fs::write(&bytes_path, postcard::to_allocvec(&snapshot).unwrap()).unwrap();
        std::fs::write(&schema_path, schema()).unwrap();
        // The draft runner discards the synthetic game. Report the exact
        // changes against its predecessor in the bounded panic excerpt.
        let recorded = std::fs::read(&bytes_path).unwrap();
        let mut delta = Vec::new();
        let mut old = 0;
        for (i, &byte) in recorded.iter().enumerate() {
            if previous.get(old) != Some(&byte) {
                if recorded
                    .get(i + 1..i + 15)
                    .is_some_and(|next| previous.get(old..old + 14) == Some(next))
                {
                    delta.push(format!("+{i}={byte}"));
                    continue;
                }
                delta.push(format!("{i}={byte}"));
            }
            old += 1;
        }
        panic!(
            "recorded {} and {} for version {version} and removed older fixtures: commit them\n{} {} {}\n{}",
            shown(&schema_path),
            shown(&bytes_path),
            recorded.len(),
            schema().trim(),
            blake3::hash(&recorded),
            delta.join(" ")
        );
    }
    if !schema_path.exists() {
        // A wire-neutral edit at the same version: the committed snapshot below
        // must still restore, which is what proves the bytes did not move.
        std::fs::write(&schema_path, schema()).unwrap();
        panic!(
            "re-recorded {} at version {version}: commit it if the snapshot below still restores",
            shown(&schema_path)
        );
    }
    let recorded = std::fs::read_to_string(&schema_path).unwrap();
    assert_eq!(
        recorded,
        schema(),
        "snapshot/records.rs changed at version {version}. If the encoding changed (a field \
         added, removed, moved or retyped), bump WORLD_SNAPSHOT_VERSION and rerun to record \
         both fixtures. If it was only a rename, a derive or formatting, with no field moved \
         or changing meaning, delete {} and rerun: the committed snapshot must still restore. \
         A bump makes every existing save unreadable",
        shown(&schema_path)
    );
    let bytes = std::fs::read(&bytes_path).unwrap();
    let decoded = postcard::from_bytes::<WorldSnapshot>(&bytes).unwrap_or_else(|error| {
        panic!(
            "{}: the snapshot no longer decodes ({error}), so the encoding changed: bump \
             WORLD_SNAPSHOT_VERSION and rerun to record both fixtures",
            shown(&bytes_path)
        )
    });
    flat()
        .0
        .restore_snapshot(&decoded, [0; 32], &|| false)
        .unwrap_or_else(|error| panic!("{}: does not restore: {error:?}", shown(&bytes_path)));
}

#[test]
fn owned_restore_reuses_the_damage_buffer_and_matches_a_borrowed_restore() {
    let saved = busy().snapshot([0; 32]).unwrap();
    let mut borrowed = flat().0;
    let mut owned = flat().0;
    borrowed.set_tick_hz(10);
    owned.set_tick_hz(10);
    let expected = borrowed
        .restore_snapshot(&saved, [0; 32], &|| false)
        .unwrap();
    assert!(!saved.hp_quarters.is_empty());
    let damage = saved.hp_quarters.as_ptr();
    let actual = owned
        .restore_snapshot_with_probe(
            std::borrow::Cow::Owned(saved),
            [0; 32],
            &|| false,
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(owned.combat.hp_quarters.as_ptr(), damage);
    assert_eq!(actual, expected);
    assert_eq!(
        owned.snapshot([0; 32]).unwrap(),
        borrowed.snapshot([0; 32]).unwrap()
    );
}
