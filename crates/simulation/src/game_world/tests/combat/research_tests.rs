use super::military::feudal;
use super::*;
use crate::{Tech, UnitKind};

#[test]
fn feudal_units_research_and_live_projectiles_replay_deterministically() {
    let run = || {
        let mut w = world();
        feudal(&mut w);
        for tech in [Tech::Forging, Tech::Fletching, Tech::ScaleMailArmor] {
            w.complete_research(PlayerId(0), tech, &mut Vec::new());
        }
        for (kind, victim, y) in [
            (UnitKind::Archer, UnitKind::Militia, 100),
            (UnitKind::Skirmisher, UnitKind::Archer, 110),
            (UnitKind::Spearman, UnitKind::Scout, 120),
        ] {
            let a = w.spawn_kind(PlayerId(0), kind, at(100, y)).unwrap();
            let b = w
                .spawn_kind(
                    PlayerId(1),
                    victim,
                    at(if kind == UnitKind::Spearman { 101 } else { 104 }, y),
                )
                .unwrap();
            w.issue_attack(PlayerId(0), a, b).unwrap();
        }
        (0..200)
            .map(|_| {
                w.advance();
                w.canonical_hash()
            })
            .collect::<Vec<_>>()
    };
    let a = run();
    let b = run();
    assert_eq!(a, b);
    assert_ne!(a.first(), a.last());
}

#[test]
fn ballistics_can_lead_a_shot_to_the_map_edge_and_resume_it() {
    let mut w = world();
    w.set_fog_disabled(true);
    feudal(&mut w);
    w.complete_research(PlayerId(0), Tech::Ballistics, &mut Vec::new());
    let a = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(4, 100))
        .unwrap();
    let b = w.spawn_villager(PlayerId(1), at(0, 100)).unwrap();
    let index = w.lookup[&b];
    let victim = &mut w.units[index].state;
    victim.previous_position.x += 128;
    victim.moving = true;
    w.launch_projectile(a, b, (4, 0), crate::ProjectileKind::Arrow, false);
    let mut save = w.snapshot([0; 32]).unwrap();
    assert_eq!(save.projectiles[0].to.x, 0);
    let width = w.config().world_width_subunits().unwrap();
    for x in [0, width - 1] {
        save.projectiles[0].to.x = x;
        let mut resumed = world();
        resumed.restore_snapshot(&save, [0; 32], &|| false).unwrap();
        assert_eq!(resumed.projectiles().next(), save.projectiles.first());
    }

    for x in [-1, width] {
        save.projectiles[0].to.x = x;
        assert!(matches!(
            world().restore_snapshot(&save, [0; 32], &|| false),
            Err(crate::SnapshotError::Projectiles)
        ));
    }
}
