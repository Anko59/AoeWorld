//! A Vassal on typed hydrology: its road to the far-bank Town Center spans the
//! river with a bridge that its builders raise and then cross.
use super::*;
use crate::game_world::terrain_fixtures::build;

#[test]
fn a_vassal_bridges_a_real_river_and_its_builders_cross() {
    let mut fixture = build("bridge");
    let world = &mut fixture.world;
    let (v, span) = world.prepare_vassal_river_demo().unwrap();
    let standing: std::collections::BTreeSet<_> = world
        .player_buildings_of(PlayerId(0), BuildingKind::Bridge)
        .map(|b| b.id)
        .collect();
    let along_x = span.from.x != span.to.x;
    let beyond = |t: TileCoord| {
        if along_x {
            t.x > span.to.x
        } else {
            t.y > span.to.y
        }
    };
    let (mut built, mut crossed) = (None, None);
    for t in 0..60_000_u32 {
        world.advance();
        if built.is_none()
            && world.buildings().any(|b| {
                b.kind == BuildingKind::Bridge && b.is_complete() && !standing.contains(&b.id)
            })
        {
            built = Some(t);
        }
        if built.is_some()
            && world
                .units()
                .any(|u| u.kind == UnitKind::Villager && beyond(u.position.tile_floor()))
        {
            crossed = Some(t);
            break;
        }
    }
    eprintln!(
        "real river {span:?}: bridge complete at {built:?}, a builder beyond it at {crossed:?}; {:?}",
        world.vassal_status(v)
    );
    assert!(built.is_some(), "{:?}", world.vassal_status(v));
    assert!(crossed.is_some(), "builders must cross the bridge");
    let first_site = |kind| {
        world
            .player_buildings_of(PlayerId(0), kind)
            .map(|b| b.id)
            .filter(|id| !standing.contains(id))
            .min()
    };
    let bridge = first_site(BuildingKind::Bridge).expect("bridge was placed");
    let road = first_site(BuildingKind::Road).expect("roads were placed");
    let roads = world
        .player_buildings_of(PlayerId(0), BuildingKind::Road)
        .count();
    eprintln!(
        "first bridge {bridge:?}, first road {road:?}, {roads} road sites when the builder crossed"
    );
    assert!(bridge < road, "the crossing enters the shared queue first");
    let evidence = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache/hierarchy");
    if evidence.is_dir() {
        std::fs::write(
            evidence.join("river-road.txt"),
            format!("span={span:?} bridge={bridge:?} first_road={road:?} built={built:?} crossed={crossed:?} roads={roads}\n"),
        )
        .unwrap();
    }
    // Re-planning keeps the span it laid: no parallel bridges.
    for _ in 0..6_000 {
        world.advance();
    }
    // Re-planning keeps what it laid: no two new bridges side by side.
    let banks: Vec<_> = world
        .buildings()
        .filter(|b| b.kind == BuildingKind::Bridge)
        .filter_map(|b| b.bridge_span.map(|s| s.from))
        .collect();
    // The river runs the whole height of the domain, so its roads may cross
    // it more than once, but never with spans side by side.
    assert!(banks.len() <= 4, "bridges after re-planning: {banks:?}");
    for (i, a) in banks.iter().enumerate() {
        for b in &banks[i + 1..] {
            assert!(
                (a.x - b.x).abs().max((a.y - b.y).abs()) > 30,
                "parallel bridges {a:?} {b:?}"
            );
        }
    }
    // Surveys forced one after another find every standing span and add none
    // beside it.
    let bridges = |world: &GameWorld| {
        world
            .player_buildings_of(PlayerId(0), BuildingKind::Bridge)
            .filter_map(|b| b.bridge_span.map(|s| (b.id, s.from)))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let kept = bridges(world);
    for _ in 0..5 {
        world.start_vassal_survey(v);
        for _ in 0..400 {
            world.advance();
        }
    }
    let after = bridges(world);
    for (id, a) in &kept {
        assert!(after.contains_key(id), "bridge {id:?} is gone");
        for (other, b) in &after {
            assert!(
                kept.contains_key(other) || (a.x - b.x).abs().max((a.y - b.y).abs()) > 30,
                "a bridge was added beside {a:?}: {b:?}"
            );
        }
    }
}

#[test]
fn walking_zones_expand_after_a_river_crossing_opens() {
    let mut fixture = build("bridge");
    let world = &mut fixture.world;
    let bridges: Vec<_> = world
        .player_buildings_of(PlayerId(0), BuildingKind::Bridge)
        .map(|b| b.id)
        .collect();
    for bridge in bridges {
        world.remove_building(bridge);
    }
    let (vassal, span) = world.prepare_vassal_river_demo().unwrap();
    world.advance();
    world.advance();
    world
        .issue_vassal_settings(PlayerId(0), vassal, crate::VassalSettings::new(50, 50, 0))
        .unwrap();
    let (tc, rect) = world
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .map(|b| (b.id, b.footprint))
        .next()
        .unwrap();
    let at = |tile| WorldPosition::from_tile_center(tile).unwrap();
    let steward = crate::game_world::economy::placement::perimeter(rect)
        .into_iter()
        .find_map(|tile| {
            world
                .spawn_kind(PlayerId(0), UnitKind::Steward, at(tile))
                .ok()
        })
        .unwrap();
    world.issue_garrison(PlayerId(0), steward, tc).unwrap();
    let across = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(span.to))
        .unwrap();
    for _ in 0..25 {
        world.advance();
    }
    assert_eq!(world.steward_town_center(steward), Some(tc));
    assert!(
        !world.economy.steward_homes[&steward].owns(at(span.from)),
        "the Steward cannot walk to the Castle bank"
    );
    assert_eq!(world.vassal_controller(across), None);

    let opened = world.tick().0;
    world.place_finished_bridge(span).unwrap();
    assert!(!world.economy.steward_homes[&steward].owns(at(span.from)));
    for _ in 0..world.config.tick_hz {
        world.advance();
    }
    assert!(
        world.economy.steward_homes[&steward].owns(at(span.from)),
        "the new walking zone is available within one game second"
    );
    eprintln!(
        "walking zone reached the other bank within {} ticks",
        world.tick().0 - opened
    );
    for _ in 0..20 {
        world.advance();
    }
    assert_eq!(world.vassal_controller(across), Some(vassal));
}
