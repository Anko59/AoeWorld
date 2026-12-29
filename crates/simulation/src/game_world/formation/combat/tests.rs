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
