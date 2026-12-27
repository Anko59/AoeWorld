//! S5-S6 and S7: attack-move into a small enemy group, and a melee crowd.
use super::*;

#[test]
fn melee_strike_census_keeps_simultaneous_hits_on_one_victim() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let attackers = [49, 51].map(|x| {
        w.spawn_kind(PlayerId(0), UnitKind::Militia, center(x, 50))
            .unwrap()
    });
    let foe = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, center(50, 50))
        .unwrap();
    for id in attackers {
        w.issue_attack(PlayerId(0), id, foe).unwrap();
    }
    w.advance();
    assert_eq!(
        new_melee_hits(&w, &attackers, &mut Default::default()),
        attackers
    );
    assert_eq!(new_hits(&w, &[foe], &mut Default::default()).len(), 1);
}

#[test]
fn attack_move_kills_ten_enemies_then_resumes_to_the_slots() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = block(&mut w, PlayerId(0), (40, 40), 10, 60);
    let foes = block(&mut w, PlayerId(1), (90, 40), 5, 10);
    let to = center(140, 43);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, to, false, true)
        .unwrap();
    // Each unit's slot at the destination, before the march starts.
    let slots = ids
        .iter()
        .map(|&id| (id, w.formation_destination_slot(id).unwrap()))
        .collect::<Vec<_>>();
    let mut cleared = None;
    let mut strikers = std::collections::BTreeSet::new();
    let mut seen = Default::default();
    for tick in 1..=4000_u32 {
        w.advance();
        strikers.extend(new_melee_hits(&w, &ids, &mut seen));
        if cleared.is_none() && foes.iter().all(|&f| w.unit(f).is_none_or(|u| u.hp == 0)) {
            cleared = Some(tick);
        }
    }
    let survivors = ids
        .iter()
        .filter(|&&id| w.unit(id).is_some_and(|u| u.hp > 0))
        .count();
    let at_destination = ids
        .iter()
        .filter(|&&id| {
            w.unit(id)
                .is_some_and(|u| u.hp > 0 && tiles_between(u.position, to) <= 8)
        })
        .count();
    let apart = |&&(id, slot): &&(EntityId, WorldPosition)| {
        w.unit(id)
            .filter(|u| u.hp > 0)
            .map(|u| tiles_between(u.position, slot))
    };
    let at_slot = |tiles: i64| {
        slots
            .iter()
            .filter_map(|s| apart(&s))
            .filter(|&d| d <= tiles)
            .count()
    };
    let (within_1, within_2) = (at_slot(1), at_slot(2));
    let still_moving = ids
        .iter()
        .filter(|&&id| w.unit(id).is_some_and(|u| u.moving))
        .count();
    let foes_alive = foes
        .iter()
        .filter(|&&f| w.unit(f).is_some_and(|u| u.hp > 0))
        .count();
    let own_idle = ids
        .iter()
        .filter(|&&f| w.unit(f).is_some_and(|u| u.task == UnitTask::Idle))
        .count();
    note(
        "attack-move-10",
        &[
            ("cleared_tick", cleared.map_or(-1, i64::from)),
            ("distinct_strikers", strikers.len() as i64),
            ("survivors", survivors as i64),
            ("foes_alive", foes_alive as i64),
            ("own_idle", own_idle as i64),
            ("at_destination", at_destination as i64),
            ("still_moving", still_moving as i64),
            ("slot_within_1_tile", within_1 as i64),
            ("slot_within_2_tiles", within_2 as i64),
        ],
    );
    // The army looks as one, so 37 soldiers deal a blow. The last enemy falls
    // at tick 1175, one soldier falls too, and the others reach their slots.
    assert_eq!((cleared, foes_alive), (Some(1175), 0));
    assert_eq!((survivors, own_idle, still_moving), (59, 59, 0));
    assert_eq!((at_destination, strikers.len()), (59, 37));
    assert!(
        within_1 * 100 >= survivors * 95,
        "{within_1} of {survivors}"
    );
    assert_eq!((within_1, within_2), (59, 59));
}

/// The same fight with a person far away: both armies are unseen AI soldiers,
/// so a finished fight returns each to its own group's slots and never lays
/// a second march over a group that still marches.
#[test]
fn unseen_attack_move_fight_ends_on_the_own_slots_with_no_second_march() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(2)]);
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(2),
        region: aoe_core::TileRect::from_xywh(5, 200, 20, 20),
        unit_zoom: true,
    }]);
    let ids = block(&mut w, PlayerId(0), (40, 40), 10, 60);
    let foes = block(&mut w, PlayerId(1), (90, 40), 5, 10);
    let to = center(140, 43);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, to, false, true)
        .unwrap();
    let slots = ids
        .iter()
        .map(|&id| (id, w.formation_destination_slot(id).unwrap()))
        .collect::<Vec<_>>();
    for _ in 0..4000 {
        w.advance();
    }
    assert!(foes.iter().all(|&f| w.unit(f).is_none_or(|u| u.hp == 0)));
    let mut apart = Vec::new();
    for (id, slot) in slots {
        let Some(u) = w.unit(id).filter(|u| u.hp > 0) else {
            continue;
        };
        assert!(!u.moving, "{id:?} is still moving");
        apart.push(tiles_between(u.position, slot));
    }
    apart.sort_unstable();
    // As near as in the watched fight. A second march laid out about the
    // marker put the last ones seven tiles away.
    assert!(
        apart.last().is_some_and(|&d| d <= 2),
        "survivors' tiles from their slots: {apart:?}"
    );
}

#[test]
fn forty_against_forty_melee_strike_count() {
    let (hits, alive) = melee_clash(10);
    // The first blow still lands at tick 129. Without the melee target cap,
    // 44 strike in the first five seconds and all 80 eventually strike. One
    // shape of the fight says little: over 96 of them as many strike as when
    // each group looked after the last (5,962 against 5,893). A soldier held
    // up for long takes another enemy, which leaves 14 alive instead of 15.
    assert_eq!(hits, (Some(129), 44, 80));
    assert_eq!(alive, (0, 14));
}

fn melee_clash(columns: usize) -> ((Option<u32>, usize, usize), (usize, usize)) {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let west = block(&mut w, PlayerId(0), (40, 40), columns, 40);
    let east = block(&mut w, PlayerId(1), (60, 40), columns, 40);
    w.issue_formation_move(
        PlayerId(0),
        &west,
        Formation::Line,
        center(64, 43),
        false,
        true,
    )
    .unwrap();
    w.issue_formation_move(
        PlayerId(1),
        &east,
        Formation::Line,
        center(44, 43),
        false,
        true,
    )
    .unwrap();
    let everyone = [west.clone(), east.clone()].concat();
    let mut seen = Default::default();
    let mut first_strike = None;
    let mut strikers = std::collections::BTreeSet::new();
    let mut within_5s = 0;
    for tick in 1..=1200_u32 {
        w.advance();
        let hits = new_melee_hits(&w, &everyone, &mut seen);
        if !hits.is_empty() {
            first_strike.get_or_insert(tick);
        }
        strikers.extend(hits);
        if first_strike.is_some_and(|first| tick == first + 100) {
            within_5s = strikers.len();
        }
    }
    let alive = |ids: &[EntityId]| {
        ids.iter()
            .filter(|&&id| w.unit(id).is_some_and(|u| u.hp > 0))
            .count()
    };
    note(
        if columns == 10 {
            "melee-40v40"
        } else {
            "melee-40v40-front"
        },
        &[
            ("first_strike_tick", first_strike.map_or(-1, i64::from)),
            ("distinct_strikers_within_5s", within_5s as i64),
            ("distinct_strikers_total", strikers.len() as i64),
            ("west_alive", alive(&west) as i64),
            ("east_alive", alive(&east) as i64),
        ],
    );
    let result = (
        (first_strike, within_5s, strikers.len()),
        (alive(&west), alive(&east)),
    );
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reports/movement");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(format!("melee-{columns}.txt")),
        format!("{result:?}\n"),
    )
    .unwrap();
    result
}
