//! Sixty mixed men on one ordinary right click: over open ground, through a gap
//! in a wood and to a goal beside another wood (#2317). With a folder
//! `.cache/ranks-picture` it also writes where everybody stood every second.
use super::super::super::group_baseline::forest;
use super::*;
use aoe_core::{Formation, TileRect};
use std::fmt::Write as _;

/// The woods: the wall with its gap of five tiles, and the one beside the goal.
const WOODS: [(i32, i32, i32, i32); 3] = [(64, 20, 3, 23), (64, 48, 3, 22), (78, 50, 28, 14)];
const GOAL: (i32, i32) = (94, 45);

#[test]
fn sixty_mixed_men_pass_a_gap_and_line_up_beside_a_wood() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(0)]);
    w.set_fog_disabled(true);
    for (x, y, width, height) in WOODS {
        forest(&mut w, TileRect::from_xywh(x, y, width, height));
    }
    let roster = [
        (UnitKind::Militia, 26),
        (UnitKind::Archer, 20),
        (UnitKind::Knight, 12),
        (UnitKind::BatteringRam, 2),
    ];
    let kinds = roster
        .into_iter()
        .flat_map(|(kind, men)| std::iter::repeat_n(kind, men))
        .collect::<Vec<_>>();
    // A crowd in no order, as a player gathers one.
    let ids = (0..kinds.len())
        .map(|n| {
            let (place, kind) = (n as i32, kinds[n * 37 % kinds.len()]);
            w.spawn_kind(PlayerId(0), kind, center(38 + place % 8, 41 + place / 8))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let goal = center(GOAL.0, GOAL.1);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
        .unwrap();
    let mut film = format!("{{\"woods\": {WOODS:?}, \"goal\": {GOAL:?}, \"frames\": [")
        .replace('(', "[")
        .replace(')', "]");
    let mut seconds = 0;
    loop {
        let men = ids.iter().map(|&id| w.unit(id).unwrap());
        let row = men
            .map(|u| format!("[\"{:?}\",{},{}]", u.kind, u.position.x, u.position.y))
            .collect::<Vec<_>>();
        let comma = if seconds == 0 { "" } else { "," };
        write!(film, "{comma}\n[{}]", row.join(",")).unwrap();
        if seconds == 240 || (seconds > 5 && ids.iter().all(|&id| !w.unit(id).unwrap().moving)) {
            break;
        }
        for _ in 0..w.config.ticks(20) {
            w.advance();
        }
        seconds += 1;
    }
    film.push_str("]}\n");
    let folder =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache/ranks-picture");
    if folder.is_dir() {
        std::fs::write(folder.join("frames.json"), film).unwrap();
    }
    let place = |id: EntityId| w.unit(id).unwrap().position;
    let late = ids
        .iter()
        .filter(|&&id| Some(place(id)) != w.formation_destination_slot(id))
        .count();
    assert_eq!(late, 0, "not in their place after {seconds} seconds");
    let of = |kind: UnitKind| {
        let own = ids.iter().filter(|&&id| w.unit(id).unwrap().kind == kind);
        own.map(|&id| place(id).x).collect::<Vec<_>>()
    };
    let first = |kind| of(kind).into_iter().max().unwrap();
    let last = |kind| of(kind).into_iter().min().unwrap();
    // Eastward: the farther east, the farther ahead.
    assert!(last(UnitKind::Militia) > first(UnitKind::Knight));
    assert!(last(UnitKind::Knight) > first(UnitKind::Archer));
    assert!(last(UnitKind::Archer) > first(UnitKind::BatteringRam));
}
