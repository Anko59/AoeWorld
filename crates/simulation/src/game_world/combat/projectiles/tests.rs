use super::*;

#[test]
fn delayed_lethal_shot_finishes_dead_shooters_record() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.set_fog_disabled(true);
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let from = WorldPosition::new(512, 512);
    let shooter = w.spawn_kind(own, crate::UnitKind::Archer, from).unwrap();
    let victim = w
        .spawn_kind(enemy, crate::UnitKind::Villager, from)
        .unwrap();
    w.launch_projectile(shooter, victim, (10_000, 0), ProjectileKind::Melee, false);
    let impact = w.projectiles().next().unwrap().impact;
    w.kill_unit(w.lookup[&shooter]);
    assert!(w.death_combat_records(own, &[shooter]).is_empty());
    w.tick = impact;
    w.advance_projectiles(&mut vec![]);
    assert_eq!(w.unit(victim).unwrap().hp, 0);
    assert!(!w.has_live_combat_record(shooter, own));
    let summary = w.death_combat_records(own, &[shooter]);
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].1.kills, 1);
    assert!(w.death_combat_records(enemy, &[shooter]).is_empty());
}

#[test]
fn pending_projectile_credit_does_not_reveal_a_death_in_fog() {
    let mut w = GameWorld::new(Default::default()).unwrap();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let from = WorldPosition::new(512, 512);
    let shooter = w.spawn_kind(own, crate::UnitKind::Archer, from).unwrap();
    let early = w
        .spawn_kind(enemy, crate::UnitKind::Villager, from)
        .unwrap();
    let late = w
        .spawn_kind(
            enemy,
            crate::UnitKind::Villager,
            WorldPosition::new(1536, 512),
        )
        .unwrap();
    assert!(w.unit_visible_to(own, early));
    w.launch_projectile(shooter, early, (10_000, 0), ProjectileKind::Melee, false);
    w.launch_projectile(shooter, late, (10_000, 0), ProjectileKind::Melee, false);
    let (first, last) = {
        let mut shots = w.projectiles();
        (shots.next().unwrap().impact, shots.next().unwrap().impact)
    };
    assert!(first < last);
    w.kill_unit(w.lookup[&shooter]);
    assert!(!w.unit_visible_to(own, early));
    w.tick = first;
    w.advance_projectiles(&mut vec![]);
    assert_eq!(w.exact_combat_kills((shooter, own)), 1);
    assert!(w.death_combat_records(own, &[shooter]).is_empty());
    w.tick = last;
    w.advance_projectiles(&mut vec![]);
    assert!(!w.has_live_combat_record(shooter, own));
    assert!(w.death_combat_records(own, &[shooter]).is_empty());
}
