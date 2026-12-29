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
