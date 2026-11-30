//! DE class rows; sources and ruleset are in docs/gameplay/hidden-bonuses.md.
use super::*;
use crate::{Tech, UnitKind};

#[test]
fn pikeman_upgrade_changes_cavalry_bonus_and_retains_blacksmith_damage() {
    let mut w = world();
    super::military::feudal(&mut w);
    let a = w
        .spawn_kind(PlayerId(0), UnitKind::Spearman, at(100, 100))
        .unwrap();
    let b = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(101, 100))
        .unwrap();
    w.complete_research(PlayerId(0), Tech::Pikeman, &mut Vec::new());
    w.complete_research(PlayerId(0), Tech::Forging, &mut Vec::new());
    w.issue_attack(PlayerId(0), a, b).unwrap();
    w.advance();
    assert_eq!(w.unit(a).unwrap().kind, UnitKind::Pikeman);
    assert_eq!(w.unit(b).unwrap().hp, 75); // (4 + 1 - 2) melee + 22 cavalry.
}
