//! Marching armies fight: enemies in sight split the army into small groups
//! that clear them with attack-move behaviour, then regroup around the General.
use super::*;

fn muster(w: &mut GameWorld, count: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| soldier(w, UnitKind::Militia, x + n % 8, y + n / 8))
        .collect()
}

fn enemies(w: &mut GameWorld, count: i32, x: i32, y: i32, spacing: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            let id = w
                .spawn_kind(
                    PlayerId(1),
                    UnitKind::Militia,
                    at(x + n % 4 * spacing, y + n / 4 * spacing),
                )
                .unwrap();
            w.units[w.lookup[&id]].state.stance = aoe_core::CombatStance::StandGround;
            // A direct write skips the stance order's wake.
            w.combat.quiet.wake(id);
            id
        })
        .collect()
}

fn alive(w: &GameWorld, ids: &[EntityId]) -> usize {
    ids.iter()
        .filter(|&&id| w.unit(id).is_some_and(|u| u.hp > 0))
        .count()
}

fn tiles(a: WorldPosition, b: WorldPosition) -> i64 {
    (i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)).isqrt() / 1024
}

#[test]
fn engaging_an_enemy_splits_the_army_into_groups_of_at_most_twenty() {
    let (mut w, _) = setup();
    let army = muster(&mut w, 60, 100, 100);
    let g = soldier(&mut w, UnitKind::General, 104, 108);
    enemies(&mut w, 4, 124, 104, 3);
    w.issue_move(g, at(160, 106)).unwrap();
    let mut most = 0;
    let mut groups_seen = 0;
    for _ in 0..600 {
        w.advance();
        let mut sizes = std::collections::BTreeMap::new();
        for &id in &army {
            if w.general_status(g).unwrap().state == GeneralState::Fighting
                && let Some(leader) = w.units[w.lookup[&id]].formation
            {
                *sizes.entry(leader).or_insert(0_usize) += 1;
            }
        }
        most = most.max(sizes.values().copied().max().unwrap_or(0));
        groups_seen = groups_seen.max(sizes.len());
    }
    assert!(
        groups_seen >= 3,
        "60 soldiers fight as {groups_seen} groups"
    );
    assert!(most <= 20, "largest fighting group has {most}");
}

#[test]
fn the_army_regroups_around_its_general_when_no_enemy_remains() {
    let (mut w, _) = setup();
    let army = muster(&mut w, 30, 100, 100);
    let g = soldier(&mut w, UnitKind::General, 104, 104);
    // Pickets stand ground ten tiles out: the army must walk to them and, with
    // no march order, would otherwise be left wherever the fight ended.
    let pickets = enemies(&mut w, 4, 112, 100, 2);
    advance(&mut w, 2500);
    assert_eq!(alive(&w, &pickets), 0);
    let p = w.unit(g).unwrap().position;
    let spread = army
        .iter()
        .filter_map(|&id| w.unit(id))
        .filter(|u| u.hp > 0)
        .map(|u| tiles(u.position, p))
        .max()
        .unwrap();
    assert!(
        spread <= 12,
        "survivors are {spread} tiles from the General"
    );
    assert!(
        army.iter().filter_map(|&id| w.unit(id)).all(|u| !u.moving),
        "the regroup has settled"
    );
}
