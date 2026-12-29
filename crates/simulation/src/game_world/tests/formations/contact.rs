use super::*;
use aoe_core::Formation;

#[test]
fn a_stand_ground_marcher_does_not_break_formation_to_chase() {
    let mut w = wide_world();
    let guard = w.spawn_militia(PlayerId(0), center(40, 40)).unwrap();
    let enemy = w.spawn_militia(PlayerId(1), center(44, 40)).unwrap();
    w.issue_stance(PlayerId(0), &[guard], aoe_core::CombatStance::StandGround)
        .unwrap();
    w.issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &[guard],
        Formation::Line,
        center(80, 40),
        false,
        true,
    )
    .unwrap();
    w.tick.0 = (4 - u64::from(guard.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(guard).unwrap().attack_target, None);
    assert_eq!(w.formation(guard), Some(Formation::Line));
}

#[test]
fn raze_camp_on_the_way_watched_and_unwatched() {
    for watched in [true, false] {
        let mut w = world();
        let own = PlayerId(0);
        let enemy = PlayerId(2);
        w.set_human_seats(&[if watched { own } else { PlayerId(1) }]);
        let ids = (0..12)
            .map(|n| {
                w.spawn_kind(own, UnitKind::Arbalester, center(40 + n % 6, 40 + n / 6))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        if watched {
            w.set_human_views(&[crate::HumanView {
                player: own,
                region: aoe_core::TileRect::from_xywh(25, 20, 200, 45),
                unit_zoom: true,
            }]);
        }
        assert_eq!(w.watched_tile(center(100, 40).tile_floor()), watched);
        let houses = [90, 93, 96, 99].map(|x| {
            w.insert_building(
                enemy,
                BuildingKind::House,
                aoe_core::TileRect::from_xywh(x, 40, 2, 2),
                true,
            )
            .unwrap()
        });
        let guards = [84, 85].map(|x| w.spawn_militia(enemy, center(x, 40)).unwrap());
        w.issue_player_formation_move(own, &ids, Formation::Line, center(200, 40), false, true)
            .unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..18000 {
            w.advance();
            for u in ids.iter().filter_map(|&id| w.unit(id)) {
                let Some((_, tile, los)) = w.unit_observer(&u) else {
                    continue;
                };
                for house in houses {
                    if let Some(b) = w.building(house) {
                        let corner = b.footprint.min;
                        if (tile.x - corner.x).pow(2) + (tile.y - corner.y).pow(2)
                            <= i32::from(los).pow(2)
                        {
                            seen.insert(house);
                        }
                    }
                }
            }
            if ids
                .iter()
                .filter_map(|&id| w.unit(id))
                .all(|u| u.position.tile_floor().x > 160)
            {
                break;
            }
        }
        assert!(
            guards
                .iter()
                .all(|&id| w.unit(id).is_none_or(|u| u.hp == 0))
        );
        if !watched {
            assert!(w.held_battle_totals().0 > 0);
        }
        assert_eq!(seen.len(), houses.len(), "watched={watched}, seen={seen:?}");
        for house in houses {
            assert!(w.building(house).is_none(), "watched={watched}, {house:?}");
        }
        assert!(
            ids.iter()
                .filter_map(|&id| w.unit(id))
                .any(|u| u.position.tile_floor().x > 160),
            "the army never marched beyond the camp, watched={watched}"
        );
    }
}
