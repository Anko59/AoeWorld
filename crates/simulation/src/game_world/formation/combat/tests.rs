use super::*;
use aoe_core::Seed;

/// 300 swordsmen march on attack-move, each with an enemy not three tiles
/// off: nobody is in reach yet, everybody has somebody to fight.
fn meeting() -> (GameWorld, Vec<EntityId>) {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let (own, foe) = (PlayerId(0), PlayerId(1));
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let (mut ids, mut enemies) = (Vec::new(), Vec::new());
    for n in 0..300 {
        let (x, y) = (40 + 4 * (n % 20), 40 + 4 * (n / 20));
        ids.push(w.spawn_militia(own, at(x, y)).unwrap());
        enemies.push(w.spawn_militia(foe, at(x + 2, y + 2)).unwrap());
    }
    w.issue_stance(foe, &enemies, CombatStance::NoAttack)
        .unwrap();
    w.issue_formation_move(own, &ids, Formation::Box, at(200, 70), false, true)
        .unwrap();
    w.tick.0 = (4 - u64::from(ids[0].0) % 4) % 4;
    (w, ids)
}

/// Each soldier used to search his place while the army was looking, one
/// after another on the tick's own thread (#2436).
#[test]
fn an_army_that_meets_an_enemy_searches_its_places_together() {
    let (mut w, ids) = meeting();
    let mut changed = Vec::new();
    w.engage_formations(&mut changed);
    assert_eq!(changed, ids, "everybody leaves the march, in order");
    for &id in &ids {
        let attacker = w.combat.attackers.get(&id).unwrap();
        assert!(attacker.resume.is_some(), "{id:?} knows his way back");
        assert_eq!(attacker.repath_tick, w.tick.0, "{id:?} searches now");
        assert!(w.movement_order(id).is_none(), "{id:?} searched already");
    }
    w.advance();
    assert!(
        w.combat.prefetch_used > 200,
        "{} of 300 searches came from the workers",
        w.combat.prefetch_used
    );
}

#[test]
fn an_army_meets_an_enemy_the_same_way_on_one_and_four_workers() {
    let play = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _) = meeting();
                let mut hashes = Vec::new();
                for _ in 0..200 {
                    w.advance();
                    hashes.push(w.canonical_hash());
                }
                hashes
            })
    };
    assert_eq!(play(1), play(4));
}

/// An army that came out of a gap abreast broke the houses on both sides of
/// the street at once, each at half the pace, and met the defenders late.
#[test]
fn men_abreast_break_one_house_together() {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let house = |w: &mut GameWorld, y| {
        let ground = TileRect::from_xywh(43, y, 2, 2);
        w.insert_building(PlayerId(1), crate::BuildingKind::House, ground, true)
            .unwrap()
    };
    let houses = [house(&mut w, 41), house(&mut w, 45)];
    let ids: Vec<_> = (40..48)
        .map(|y| w.spawn_militia(PlayerId(0), at(41, y)).unwrap())
        .collect();
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, at(100, 44), false, true)
        .unwrap();
    w.tick.0 = (4 - u64::from(ids[0].0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    let targets: Vec<_> = ids
        .iter()
        .filter_map(|id| w.combat.attackers.get(id).map(|a| a.target))
        .collect();
    assert_eq!(targets.len(), ids.len(), "everybody sees a house");
    assert!(houses.contains(&targets[0]));
    assert!(targets.iter().all(|t| *t == targets[0]), "{targets:?}");
}

#[test]
fn unwatched_marchers_in_one_cell_check_house_support_individually() {
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 40)).unwrap();
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(2)]);
    w.set_fog_disabled(true);
    let player = PlayerId(0);
    let first = w.spawn_militia(player, at(43)).unwrap();
    let second = w.spawn_militia(player, at(40)).unwrap();
    let ally = w.spawn_kind(player, UnitKind::Archer, at(46)).unwrap();
    let mut house = |x, y| {
        let ground = TileRect::from_xywh(x, y, 2, 2);
        w.insert_building(PlayerId(1), crate::BuildingKind::House, ground, true)
            .unwrap()
    };
    let supported = house(51, 40);
    let local = house(41, 42);
    w.issue_attack(player, ally, supported).unwrap();
    let ids = [first, second];
    w.issue_stance(player, &ids, CombatStance::Aggressive)
        .unwrap();
    w.issue_formation_move(player, &ids, Formation::Line, at(100), false, true)
        .unwrap();
    assert!(w.marches_unseen(w.formations.get(&first).unwrap(), player));
    w.look_on_march(&[first], &mut Vec::new());
    assert_eq!(w.unit(first).unwrap().attack_target, Some(supported));
    assert_eq!(w.unit(second).unwrap().attack_target, Some(local));
}
