//! A march delegates to bounded, homogeneous ordinary movement groups.
use super::*;
#[test]
fn unreachable_early_archer_squads_do_not_starve_a_reachable_later_squad() {
    let (mut w, _) = setup();
    // Four full archer squads cannot leave this sealed courtyard. The fifth
    // stands outside it and can shoot the same visible enemy.
    for n in 0..60 {
        soldier(&mut w, UnitKind::Archer, 100 + n % 10, 100 + n / 10);
    }
    for n in 0..15 {
        soldier(&mut w, UnitKind::Archer, 120 + n % 5, 100 + n / 5);
    }
    let g = soldier(&mut w, UnitKind::General, 122, 108);
    for n in 96..=115 {
        for tile in [
            TileCoord::new(n, 96),
            TileCoord::new(n, 115),
            TileCoord::new(96, n),
            TileCoord::new(115, n),
        ] {
            w.economy.blocked_tiles.insert(tile);
        }
    }
    w.collision_closed(aoe_core::TileRect::from_xywh(96, 96, 20, 20));
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(128, 100))
        .unwrap();
    assert!(w.unit_visible_to(PlayerId(0), enemy));
    for _ in 0..6 {
        advance(&mut w, 40);
        assert!(w.general_work().orders <= 32, "bounded decision work");
        if w.unit(enemy).is_none_or(|u| u.hp < u.max_hp) {
            return;
        }
        assert_eq!(w.general_status(g).unwrap().state, GeneralState::Fighting);
        if w.units().any(|u| {
            u.player == PlayerId(0) && u.position.x > 116 * 1024 && u.attack_target == Some(enemy)
        }) {
            return;
        }
    }
    panic!("the reachable fifth squad never received its fight order");
}

#[test]
fn a_general_leads_the_unique_units_around_him_by_their_class() {
    let (mut w, _) = setup();
    let kinds = fixture::unique_units(
        &mut w,
        PlayerId(1),
        [
            (UnitKind::Champion, 6),
            (UnitKind::Arbalester, 0),
            (UnitKind::HeavyCavalryArcher, 36),
            (UnitKind::Paladin, 12),
            (UnitKind::BombardCannon, 13),
            (UnitKind::Monk, 18),
        ],
    );
    let ids = kinds.map(|kind| soldier(&mut w, kind, 100 + kind as i32 % 6, 100));
    let g = soldier(&mut w, UnitKind::General, 102, 104);
    advance(&mut w, 20);
    let led = ids.map(|id| w.general_controller(id) == Some(g));
    assert_eq!(led, [true, true, true, true, true, false]);
    let status = w.general_status(g).unwrap();
    assert_eq!(status.counts, [1, 2, 1, 1, 0]);
}
