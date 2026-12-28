use super::super::Ai;
use aoe_sdk::UnitKind;

#[test]
fn own_archer_price_does_not_change_enemy_strength() {
    let mut ai = Ai::default();
    let kind = UnitKind::Archer;
    let public = ai.enemy_profile(kind);
    let mut own = public;
    own.worth *= 2.0;
    ai.own_profiles.insert(kind as u16, own);
    assert_eq!(ai.profile(kind).worth, own.worth);
    assert_ne!(own.worth, public.worth);
    assert_eq!(ai.enemy_profile(kind).worth, public.worth);
}
