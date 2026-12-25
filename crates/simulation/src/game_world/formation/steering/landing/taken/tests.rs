use super::*;

fn simply_apart(places: &[WorldPosition], to: WorldPosition) -> bool {
    places
        .iter()
        .all(|&other| path::squared(other, to) >= APART * APART)
}

#[test]
fn places_by_tile_answer_as_a_look_at_every_place_does() {
    let mut seed = 7_u32;
    let mut random = |span: i32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as i32 % span
    };
    let (mut taken, mut places) = (Taken::default(), Vec::new());
    let mut answers = [0; 2];
    for _ in 0..4_000 {
        // Around the origin, so that tiles on both sides of zero are asked for.
        let to = WorldPosition::new(random(24 * 1024) - 4096, random(24 * 1024) - 4096);
        let apart = simply_apart(&places, to);
        assert_eq!(taken.apart(to), apart, "{to:?}");
        answers[usize::from(apart)] += 1;
        // Some stay where they stand, however near to another.
        if apart || random(16) == 0 {
            taken.push(to);
            places.push(to);
        }
    }
    assert!(answers.iter().all(|&n| n > 200), "{answers:?}");
}

#[test]
fn places_are_apart_from_half_a_tile_on_also_across_a_tile_edge() {
    let mut taken = Taken::default();
    taken.push(WorldPosition::new(1023, 512));
    for (x, apart) in [
        (1023 + 511, false),
        (1023 + 512, true),
        (1023 - 511, false),
        (1023 - 512, true),
    ] {
        assert_eq!(taken.apart(WorldPosition::new(x, 512)), apart, "{x}");
    }
}

/// Every member of a big group walks part of the way: each looks at the few
/// places around its own, not at all those given before it.
#[test]
fn a_big_group_landing_short_compares_few_places() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let ids = (0..400)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(40 + n % 20, 100 + n / 20))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let goal = at(200, 110);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
        .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    // Slots far ahead of the bodies: none is within reach this turn.
    let group = w.formations.get_mut(&leader).unwrap();
    group.progress += 40 * 1024;
    for member in &mut group.members {
        member.progress += 30 * 1024;
    }
    COMPARED.set(0);
    assert!(w.place_riding_group(leader, &mut Vec::new()));
    let compared = COMPARED.get();
    assert!(
        (100..=400 * 16).contains(&compared),
        "{compared} places compared for 400 members"
    );
}
