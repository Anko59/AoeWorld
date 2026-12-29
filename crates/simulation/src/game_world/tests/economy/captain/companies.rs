//! A march delegates to bounded, homogeneous ordinary movement groups.
use super::*;
#[test]
fn unreachable_early_archer_companies_do_not_starve_a_reachable_later_company() {
    let (mut w, _) = setup();
    // Four full archer companies cannot leave this sealed courtyard. The fifth
    // stands outside it and can shoot the same visible enemy.
    for n in 0..60 {
        soldier(&mut w, UnitKind::Archer, 100 + n % 10, 100 + n / 10);
    }
    for n in 0..15 {
        soldier(&mut w, UnitKind::Archer, 120 + n % 5, 100 + n / 5);
    }
    let g = soldier(&mut w, UnitKind::Captain, 122, 108);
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
        assert!(w.captain_work().orders <= 32, "bounded decision work");
        if w.unit(enemy).is_none_or(|u| u.hp < u.max_hp) {
            return;
        }
        assert_eq!(w.captain_status(g).unwrap().state, CaptainState::Fighting);
        if w.units().any(|u| {
            u.player == PlayerId(0) && u.position.x > 116 * 1024 && u.attack_target == Some(enemy)
        }) {
            return;
        }
    }
    panic!("the reachable fifth company never received its fight order");
}

#[test]
fn a_captain_leads_the_unique_units_around_him_by_their_class() {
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
    let g = soldier(&mut w, UnitKind::Captain, 102, 104);
    advance(&mut w, 20);
    let led = ids.map(|id| w.captain_controller(id) == Some(g));
    assert_eq!(led, [true, true, true, true, true, false]);
    let status = w.captain_status(g).unwrap();
    assert_eq!(status.counts, [1, 2, 1, 1, 0]);
}

#[test]
fn splitting_promotes_one_sergeant_and_preserves_both_companies_on_load() {
    let (mut w, _) = setup();
    let men: Vec<_> = (0..5)
        .map(|n| soldier(&mut w, UnitKind::Militia, 100 + n, 100))
        .collect();
    let g = soldier(&mut w, UnitKind::Captain, 102, 104);
    assert!(!w.split_company(g, men[1]), "only a company can be split");
    assert!(w.split_company(g, men[0]));
    let check = |w: &GameWorld| {
        let companies = &w.economy.captains.armies[&g].companies;
        assert_eq!(companies.len(), 2);
        assert_eq!(companies[0].members, men[..3]);
        assert_eq!(companies[1].members, men[3..]);
        for (i, &id) in men.iter().enumerate() {
            assert_eq!(w.captain_controller(id), Some(g));
            assert_eq!(w.unit(id).unwrap().sergeant, i == 0 || i == 3);
        }
    };
    check(&w);
    let (loaded, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(report.units_lost, 0, "{report:?}");
    check(&loaded);
}

#[test]
fn a_split_cannot_create_an_eleventh_fighting_company() {
    let (mut w, _) = setup();
    let men: Vec<_> = (0..20)
        .map(|n| soldier(&mut w, UnitKind::Militia, 100 + n, 100))
        .collect();
    let g = soldier(&mut w, UnitKind::Captain, 102, 104);
    for _ in 1..10 {
        let company = w.economy.captains.armies[&g]
            .companies
            .iter()
            .find(|c| c.members.len() > 1)
            .unwrap();
        assert!(w.split_company(g, company.members[0]));
    }
    let before = w.canonical_hash();
    for man in men {
        assert!(!w.split_company(g, man));
    }
    assert_eq!(w.canonical_hash(), before);
}

#[test]
fn a_split_cannot_use_the_company_promised_to_a_paid_recruit() {
    let (mut w, _) = setup();
    for n in 0..5 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(10 + 3 * n, 19, 2, 2),
            true,
        )
        .unwrap();
    }
    let mut men = Vec::new();
    for n in 0..161 {
        men.push(soldier(
            &mut w,
            UnitKind::Militia,
            100 + n % 15,
            100 + n / 15,
        ));
    }
    let g = soldier(&mut w, UnitKind::Captain, 102, 104);
    let range = w
        .insert_building(
            PlayerId(0),
            BuildingKind::ArcheryRange,
            TileRect::from_xywh(110, 80, 3, 3),
            true,
        )
        .unwrap();
    w.issue_captain_mix(PlayerId(0), g, [0, 100, 0, 0, 0])
        .unwrap();
    w.issue_captain_training(PlayerId(0), g, true).unwrap();
    decide(&mut w);
    assert_eq!(w.building(range).unwrap().production_queue.len(), 1);
    assert_eq!(w.captain_status(g).unwrap().queued, 1);
    assert!(!w.split_company(g, men[0]));
    w.issue_captain_training(PlayerId(0), g, false).unwrap();
    advance(&mut w, 1200);
    let status = w.captain_status(g).unwrap();
    assert_eq!(status.counts[1], 1);
    assert_eq!(status.army_size, 162);
}
