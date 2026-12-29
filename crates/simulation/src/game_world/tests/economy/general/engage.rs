//! Share of a General's soldiers that fight when their army meets an enemy.
use super::*;

/// The General orders wounded soldiers home with No Attack. Only a tick of
/// actual progress home interrupts a stall. Waiting or walking away does not.
fn withdrawing(w: &GameWorld, u: &crate::GameUnit) -> bool {
    use crate::game_world::movement_step::slots::squared;
    if !u.moving
        || u.stance != aoe_core::CombatStance::NoAttack
        || u.hp * 3 >= u.max_hp
        || w.units[w.lookup[&u.id]].route_issuer != Some(crate::OrderIssuer::General)
    {
        return false;
    }
    w.general_controller(u.id)
        .and_then(|g| w.economy.generals.armies.get(&g))
        .is_some_and(|army| {
            squared(u.position, army.home) < squared(u.previous_position, army.home)
        })
}

const MIX: [UnitKind; 8] = [
    UnitKind::Militia,
    UnitKind::Spearman,
    UnitKind::Archer,
    UnitKind::Knight,
    UnitKind::Crossbowman,
    UnitKind::ManAtArms,
    UnitKind::Pikeman,
    UnitKind::Skirmisher,
];

/// A block of `count` mixed soldiers, `width` wide, from `(x, y)`.
fn army(w: &mut GameWorld, player: u8, count: i32, width: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(
                PlayerId(player.into()),
                MIX[n as usize % MIX.len()],
                at(x + n % width, y + n / width),
            )
            .unwrap()
        })
        .collect()
}

fn engagement(defender_offset: i32) -> f64 {
    let (mut w, _) = setup();
    w.set_fog_disabled(true);
    let mut mine = army(&mut w, 0, 190, 19, 60, 100);
    army(&mut w, 1, 120, 12, 120, 100 + defender_offset);
    let general = soldier(&mut w, UnitKind::General, 70, 112);
    mine.push(general);
    w.issue_move(general, at(125, 106)).unwrap();

    // No upgrades in this battle. Count soldiers within two tiles of attack range.
    let mut soldiers: Vec<_> = mine
        .into_iter()
        .map(|id| {
            let reach = crate::game_world::navy::attack_range(&w.unit_stats(id).unwrap())
                + 2 * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
            (id, reach * reach, 0u32, 0u32)
        })
        .collect();
    let mut enemies = Vec::new();
    let (mut in_reach, mut fighting) = (0, 0);
    for _ in 0..1_800 {
        w.advance();
        enemies.clear();
        enemies.extend(
            w.units()
                .filter(|u| u.hp > 0 && u.player != PlayerId(0))
                .map(|u| u.position),
        );
        if enemies.is_empty() {
            break;
        }
        for (id, reach_squared, streak, longest) in &mut soldiers {
            let Some(u) = w.unit(*id).filter(|u| u.hp > 0) else {
                continue;
            };
            if !enemies.iter().any(|e| {
                i64::from(e.x - u.position.x).pow(2) + i64::from(e.y - u.position.y).pow(2)
                    <= *reach_squared
            }) {
                *streak = 0;
                continue;
            }
            in_reach += 1;
            if withdrawing(&w, &u) {
                assert!(
                    u.attack_target.is_none(),
                    "wounded {id:?} attacked on its way home"
                );
                *streak = 0;
            } else if u.attack_target.is_some() {
                fighting += 1;
                *streak = 0;
            } else {
                *streak += 1;
                *longest = (*longest).max(*streak);
            }
        }
    }
    assert!(
        in_reach > 0,
        "offset {defender_offset}: the armies must meet"
    );
    let stuck = soldiers
        .iter()
        .filter(|(_, _, _, longest)| *longest > 6 * 20)
        .count();
    assert!(
        stuck <= 5,
        "offset {defender_offset}: {stuck} idle in reach"
    );
    f64::from(fighting) * 100.0 / f64::from(in_reach)
}

#[test]
fn a_general_army_engages_idle_defenders() {
    // A one-tick difference in a wounded retreat can change the battle.
    let shares = [-2, -1, 0, 1, 2].map(engagement);
    assert!(
        shares.iter().all(|&share| share >= 80.0),
        "engagement {shares:?}"
    );
    let mean = shares.iter().sum::<f64>() / shares.len() as f64;
    assert!(mean >= 85.0, "mean engagement {mean}%: {shares:?}");
}
