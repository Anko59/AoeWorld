//! Replays the mixed-army orders used for the Eurasia forest and river clash.
use crate::{GameWorld, UnitKind, UnitTask};
use aoe_core::{CombatStance, EntityId, Formation, PlayerId, TileCoord, WorldPosition};
use std::collections::BTreeSet;

fn at(tile: TileCoord) -> WorldPosition {
    WorldPosition::from_tile_center(tile).unwrap()
}

// A forest flank has three allied cohorts: a Line attack-move, idle soldiers
// and Defensive soldiers. All three face the same four enemy unit classes.
fn forest_flank(w: &mut GameWorld, edge: TileCoord, direction: (i32, i32)) -> [Vec<EntityId>; 3] {
    let (dx, dy) = direction;
    let tile = |line, side| {
        TileCoord::new(
            edge.x + line * dx - side * dy,
            edge.y + line * dy + side * dx,
        )
    };
    let kinds = [
        UnitKind::Militia,
        UnitKind::Archer,
        UnitKind::Knight,
        UnitKind::Crossbowman,
    ];
    let own = PlayerId(0);
    w.spawn_kind(own, UnitKind::Scout, at(tile(1, 0))).unwrap();
    let mut groups = [Vec::new(), Vec::new(), Vec::new()];
    for line in 0..10 {
        for side in -8..=8 {
            let square = tile(line, side);
            if !w.tile_passable(square) || (line == 1 && side == 0) || (4..6).contains(&line) {
                continue;
            }
            let player = if line < 4 { own } else { PlayerId(1) };
            let kind = kinds[((line + side + 8) % 4) as usize];
            let id = w.spawn_kind(player, kind, at(square)).unwrap();
            if player == own {
                let cohort = if side < -2 {
                    0
                } else if side > 2 {
                    2
                } else {
                    1
                };
                groups[cohort].push(id);
            }
        }
    }
    let soldiers = groups.iter().flatten().copied().collect::<Vec<_>>();
    w.general_player_order(own, &soldiers, None);
    w.issue_stance(own, &groups[2], CombatStance::Defensive)
        .unwrap();
    w.issue_player_formation_move(
        own,
        &groups[0],
        Formation::Line,
        at(tile(9, 0)),
        false,
        true,
    )
    .unwrap();
    groups
}

fn fight() -> ([u8; 32], BTreeSet<EntityId>) {
    // CI uses prepared river pages. The private match uses the same orders on
    // the source map, with its existing forest determining the flank's heading.
    let mut w = crate::game_world::terrain_fixtures::build("river").world;
    let (general, _, goal) = w.prepare_general_river_demo(0).unwrap();
    w.set_tick_hz(20);
    w.set_fog_disabled(false);
    for _ in 0..24 {
        w.advance();
    }
    assert!(w.general_status(general).unwrap().army_size > 0);
    w.issue_player_formation_move(PlayerId(0), &[general], Formation::Line, goal, false, true)
        .unwrap();
    let edge = TileCoord::new(170, 170);
    crate::game_world::terrain_fixtures::trees(
        &mut w,
        aoe_core::TileRect::from_xywh(166, 160, 3, 21),
    );
    let groups = forest_flank(&mut w, edge, (1, 0));
    assert!(
        groups[1]
            .iter()
            .all(|&id| w.unit(id).unwrap().task == UnitTask::Idle)
    );
    w.set_damage_observation(true);
    let mut fighters = BTreeSet::new();
    for _ in 0..400 {
        w.advance();
        fighters.extend(
            w.take_damage_observations()
                .into_iter()
                .map(|hit| hit.attacker),
        );
    }
    for (name, members) in ["attack-move", "idle", "defensive"].into_iter().zip(groups) {
        let engaged = members.iter().filter(|id| fighters.contains(*id)).count();
        assert!(
            engaged * 2 >= members.len() && engaged > 0,
            "{name}: {engaged}/{} dealt damage",
            members.len()
        );
    }
    (w.canonical_hash(), fighters)
}

#[test]
fn mixed_attack_move_idle_and_defensive_cohorts_fight_at_the_forest_edge() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(fight)
    };
    assert_eq!(
        run(1),
        run(4),
        "the same soldiers fight at either worker count"
    );
}
