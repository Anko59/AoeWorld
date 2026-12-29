//! DE elevation, fractional HP, and primary/secondary arrow rules.
use super::*;
use crate::UnitKind;

#[test]
fn hill_fractional_health_is_replay_state_even_when_displayed_hp_matches() {
    let mut w = world();
    let a = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(104, 100))
        .unwrap();
    let v = w.spawn_villager(PlayerId(1), at(100, 100)).unwrap();
    hills(&mut w, true);
    hit(&mut w, a, v, 1, 0, DamageKind::Pierce);
    let fractional = w.canonical_hash();
    let displayed_hp = w.unit(v).unwrap().hp;
    w.combat.hp_quarters[v.0 as usize] = 0;
    assert_eq!(w.unit(v).unwrap().hp, displayed_hp);
    assert_ne!(w.canonical_hash(), fractional);
}

fn hills(w: &mut GameWorld, rising: bool) {
    use aoe_map::*;
    let (mut p, mut pages, water) = super::super::economy::fixture::flat_fixture(false);
    p.request.requested_side_meters = 15_360;
    if rising {
        pages[0].geographic_height_centimeters = vec![0, 768_000, 0, 768_000];
    }
    for (level, page) in p.environment.elevation.levels.iter_mut().zip(&pages) {
        level.ordered_page_root = ordered_page_root(std::slice::from_ref(page)).unwrap();
    }
    let p = MapPackage::with_prepared_environment(
        1,
        p.request,
        Vec::new(),
        p.projection,
        p.provenance,
        p.environment,
    )
    .unwrap();
    w.terrain =
        crate::terrain::Terrain::from_prepared_package(&p, pages, water, Vec::new(), Vec::new())
            .unwrap();
}

fn hit(
    w: &mut GameWorld,
    attacker: EntityId,
    target: EntityId,
    attack: u16,
    bonus: u16,
    kind: DamageKind,
) {
    w.resolve_hit(
        (attacker, PlayerId(0)),
        target,
        attack,
        bonus,
        kind,
        &mut Vec::new(),
    );
}
