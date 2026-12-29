//! Synthetic DAT graphs: no licensed pixels or files are needed.
use super::*;
use de_survey::graphics::Animation;

fn graphic(id: i16, file: &str, layer: u8) -> (i16, Graphic) {
    let animation = Animation {
        file: file.into(),
        sprite: -1,
        frames: 1,
        angles: 1,
        seconds: 0.0,
        replay_delay: 0.0,
    };
    let part = Part {
        animation,
        graphic: id,
        x: 0,
        y: 0,
        layer,
    };
    (
        id,
        Graphic {
            parts: vec![part],
            particles: Vec::new(),
        },
    )
}

fn unit(id: i16, standing: i16, annexes: &[(i16, [f32; 2])]) -> (i16, de_units::Unit) {
    let building = de_units::Building {
        construction: -1,
        snow: -1,
        destruction: -1,
        rubble: -1,
        researching: -1,
        research_complete: -1,
        foundation: 27,
        transform_unit: -1,
        train_seconds: None,
        annexes: annexes
            .iter()
            .map(|&(unit, offset)| de_units::Annex { unit, offset })
            .collect(),
    };
    let unit = de_units::Unit {
        id,
        icon: -1,
        name: String::new(),
        class: 0,
        standing,
        dying: -1,
        dead: -1,
        walking: -1,
        running: -1,
        attack: -1,
        projectile: -1,
        speed: 0.0,
        work_rate: 0.0,
        projectile_arc: None,
        work: -1,
        carrying: -1,
        release: -1,
        footprint: [4.0; 2],
        damage: Vec::new(),
        building: Some(building),
    };
    (id, unit)
}

fn assemble(
    graphics: Vec<(i16, Graphic)>,
    units: Vec<(i16, de_units::Unit)>,
    head: &str,
) -> Vec<(String, [f32; 2])> {
    let graphics: BTreeMap<_, _> = graphics.into_iter().collect();
    let units: BTreeMap<_, _> = units.into_iter().collect();
    let mut resolver = Resolver {
        install: Path::new("absent"),
        graphics: &graphics,
        units: &units,
        directory: PathBuf::from("absent"),
        disabled: BTreeSet::new(),
        sources: BTreeSet::new(),
        fires: BTreeMap::new(),
    };
    resolver
        .assembled(1, Some(head))
        .unwrap()
        .into_iter()
        .map(|p| (p.source, p.misplacement))
        .collect()
}

#[test]
fn later_age_heads_replace_shared_dark_age_annexes_at_the_origin() {
    for age in [2, 3] {
        let prefix = format!("b_west_town_center_age{age}");
        let head = format!("{prefix}_back_x1");
        let graphics = vec![
            graphic(10, &head, 20),
            graphic(11, &format!("{prefix}_main_x1"), 20),
            graphic(12, &format!("{prefix}_center_x1"), 20),
            graphic(13, &format!("{prefix}_front_x1"), 20),
            graphic(21, "b_dark_town_center_age1_main_x1", 20),
            graphic(22, "b_dark_town_center_age1_center_x1", 20),
            graphic(23, "b_dark_town_center_age1_front_x1", 20),
        ];
        let units = vec![
            unit(
                1,
                10,
                &[(2, [1.0, -1.0]), (3, [-0.5, 0.5]), (4, [-1.0, 1.0])],
            ),
            unit(2, 21, &[]),
            unit(3, 22, &[]),
            unit(4, 23, &[]),
        ];
        let parts = assemble(graphics, units, &head);
        let expected: Vec<_> = ["main", "back", "center", "front"]
            .map(|part| (format!("de/{prefix}_{part}_x1.sld"), [0.0; 2]))
            .into_iter()
            .collect();
        assert_eq!(parts, expected, "age {age}");
    }
}

#[test]
fn wooden_bridges_require_both_complete_axes() {
    let dir = tempfile::tempdir().unwrap();
    let mut graphics = BTreeMap::new();
    let pieces = [
        "a_top", "a_middle", "a_bottom", "b_top", "b_middle", "b_bottom",
    ];
    for (i, piece) in pieces.iter().enumerate() {
        for (prefix, base) in [("", 10), ("wood_", 20)] {
            let file = format!("s_bridge_{prefix}{piece}_x1");
            let (id, g) = graphic(base + i as i16, &file, 20);
            graphics.insert(id, g);
            if id != 25 {
                std::fs::write(dir.path().join(format!("{file}.sld")), []).unwrap();
            }
        }
    }
    let mut resolver = Resolver {
        install: dir.path(),
        graphics: &graphics,
        units: &BTreeMap::new(),
        directory: dir.path().to_owned(),
        disabled: BTreeSet::new(),
        sources: BTreeSet::new(),
        fires: BTreeMap::new(),
    };
    let mut recipes: Vec<_> = (0..6)
        .map(|i| dat::BuildingComposition {
            unit_id: 605 + i,
            footprint: [1.0; 2],
            foundation_terrain: -1,
            foundation_slp: None,
            foundation_size: [0; 2],
            parts: resolver.parts(10 + i as i16, [0.0; 2]).unwrap(),
            construction: vec![],
            states: vec![],
            damage: vec![],
        })
        .collect();
    resolver.wooden_bridges(&mut recipes).unwrap();
    assert!(recipes.iter().all(|b| b.states.is_empty()));
    assert_eq!(resolver.sources.len(), 6);
    std::fs::write(dir.path().join("s_bridge_wood_b_bottom_x1.sld"), []).unwrap();
    resolver.wooden_bridges(&mut recipes).unwrap();
    assert_eq!(resolver.sources.len(), 12);
    for (recipe, piece) in recipes.iter().zip(pieces) {
        assert_eq!(recipe.states[0].role, 5);
        assert_eq!(
            recipe.states[0].parts[0].source,
            format!("de/s_bridge_wood_{piece}_x1.sld")
        );
    }
}
