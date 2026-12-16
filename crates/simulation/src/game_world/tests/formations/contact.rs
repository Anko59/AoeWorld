use super::*;
use aoe_core::Formation;

#[test]
fn an_idle_members_contact_reaction_keeps_its_offensive_resume() {
    let mut w = wide_world();
    let ids = army(&mut w, 3);
    let enemy = w.spawn_militia(PlayerId(1), center(42, 40)).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        aoe_core::Formation::Line,
        center(140, 40),
        false,
        true,
    )
    .unwrap();
    let slot = w.formation_destination_slot(ids[0]).unwrap();
    // A stopped member reacts through ordinary idle retaliation. Moving
    // members use the formation's bounded engage look, regardless of owner.
    let index = w.lookup[&ids[0]];
    w.units[index].state.moving = false;
    w.units[index].state.planning = false;
    w.units[index].state.task = UnitTask::Idle;
    w.retaliate(index, enemy, &mut Vec::new());
    assert_eq!(w.unit(ids[0]).unwrap().attack_target, Some(enemy));
    assert_eq!(
        w.combat.attackers[&ids[0]].resume.map(|resume| resume.slot),
        Some(slot)
    );
}

#[test]
fn ordinary_player_groups_can_share_a_pace_without_a_general() {
    let run = |limit| {
        let mut w = wide_world();
        let id = w.spawn_militia(PlayerId(0), center(40, 40)).unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &[id],
            Formation::Line,
            center(180, 40),
            false,
            true,
        )
        .unwrap();
        if let Some(pace) = limit {
            let before = w.canonical_hash();
            assert!(w.issue_formation_pace(PlayerId(1), id, Some(pace)).is_err());
            assert!(
                w.issue_formation_pace(PlayerId(0), id, Some((0, 1)))
                    .is_err()
            );
            assert_eq!(before, w.canonical_hash());
            w.issue_formation_pace(PlayerId(0), id, Some(pace)).unwrap();
            assert_ne!(before, w.canonical_hash(), "pace is deterministic state");
        }
        for _ in 0..100 {
            w.advance();
        }
        (
            w.unit(id).unwrap().position.x,
            w.formation_anchor(id).unwrap().x,
        )
    };
    let (normal, _) = run(None);
    let (limited, anchor) = run(Some((15, 1)));
    assert!(
        limited < normal,
        "ordinary coordination slows this selection"
    );
    assert!(
        anchor - center(40, 40).x <= 1500,
        "the route anchor respects the cap"
    );
    assert!(
        limited > center(40, 40).x,
        "the coordinated group keeps advancing"
    );
}

/// A member that cannot fight back must keep marching with its attack-move
/// group. Fleeing would detach it with no slot to resume, stranding a ram or a
/// monk away from the army.
#[test]
fn an_attack_move_member_that_cannot_fight_back_keeps_marching_when_hit() {
    // A formation refuses villagers, Vassals, Stewards and ships
    // (`formation/selection.rs`), so the non-fighters that can actually march
    // under an attack-move are the ram and the monk.
    for kind in [UnitKind::BatteringRam, UnitKind::Monk] {
        let mut w = wide_world();
        w.set_fog_disabled(true);
        let mut ids = (0..4)
            .map(|n| {
                w.spawn_kind(PlayerId(0), UnitKind::Militia, center(40 + n, 40))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let carried = w.spawn_kind(PlayerId(0), kind, center(44, 40)).unwrap();
        ids.push(carried);
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Box,
            center(180, 40),
            false,
            true,
        )
        .unwrap();
        w.advance();
        let at = w.unit(carried).unwrap().position.tile_floor();
        // An enemy militia is not a ram's target, and a monk cannot attack.
        let enemy = w
            .spawn_kind(PlayerId(1), UnitKind::Militia, center(at.x + 1, at.y))
            .unwrap();
        w.units[w.lookup[&enemy]].state.stance = aoe_core::CombatStance::NoAttack;
        let mut changed = Vec::new();
        w.retaliate(w.lookup[&carried], enemy, &mut changed);
        assert!(
            w.formation(carried).is_some(),
            "{kind:?} left its attack-move group after being hit"
        );
        assert_eq!(
            w.unit(carried).unwrap().attack_target,
            None,
            "{kind:?} cannot fight back and must not acquire a target"
        );
    }
}

#[test]
fn attack_move_group_engages_every_archer_on_the_same_look() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids: Vec<_> = (0..200)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Archer,
                center(65 + n % 14, 65 + n / 14),
            )
            .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Box,
        center(140, 71),
        false,
        true,
    )
    .unwrap();
    for n in 0..300 {
        w.spawn_villager(PlayerId(1), center(65 + n % 14, 65 + n / 14))
            .unwrap();
    }
    w.tick.0 = (4 - u64::from(ids[0].0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(
        ids.iter()
            .filter(|&&id| w.unit(id).unwrap().attack_target.is_some())
            .count(),
        ids.len()
    );
}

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
fn distant_attackers_do_not_reserve_all_engagements_around_an_enemy() {
    let own = PlayerId(0);
    let foe = PlayerId(1);
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let target = w.spawn_militia(foe, center(43, 40)).unwrap();
    let marcher = w.spawn_militia(own, center(40, 40)).unwrap();
    for x in 120..132 {
        let distant = w.spawn_militia(own, center(x, 100)).unwrap();
        w.issue_attack_in_combat_phase(own, distant, target)
            .unwrap();
    }
    assert!(w.attack_spot_free(marcher, target));
    w.issue_formation_move(
        own,
        &[marcher],
        Formation::Line,
        center(80, 40),
        false,
        true,
    )
    .unwrap();
    w.tick.0 = (4 - u64::from(marcher.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(marcher).unwrap().attack_target, Some(target));
    assert!(w.combat.attackers[&marcher].resume.is_some());
}

/// A march of `count` militia along row 50 toward x = 230 past an enemy house
/// three tiles off the road. Returns the world, the army and the house.
fn march_past_house(human: bool, count: i32) -> (GameWorld, Vec<EntityId>, EntityId) {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(if human { 0 } else { 1 })]);
    let ids = (0..count)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(30 + n % 5, 50 + n / 5),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    w.prepare_navigation(&|| false).unwrap();
    let house = w
        .insert_building(
            PlayerId(2),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(120, 56, 2, 2),
            true,
        )
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(230, 52),
        false,
        true,
    )
    .unwrap();
    queue_after(&mut w, PlayerId(0), &ids, (230, 52), true);
    (w, ids, house)
}

/// An attack-move army marching past an enemy building within sight attacks
/// it before the march ends, whoever owns the seat.
#[test]
fn an_attack_move_army_engages_a_building_it_passes_on_the_march() {
    let mut missed = Vec::new();
    for (human, count) in [(true, 20), (false, 20), (true, 300), (false, 300)] {
        let (mut w, ids, house) = march_past_house(human, count);
        let mut engaged = false;
        for _ in 0..6000 {
            w.advance();
            engaged |= ids
                .iter()
                .any(|id| w.unit(*id).is_some_and(|u| u.attack_target == Some(house)));
            if engaged
                || w.unit(ids[0])
                    .is_none_or(|u| u.position.tile_floor().x > 200)
            {
                break;
            }
        }
        if !engaged {
            missed.push((human, count));
        }
    }
    assert!(
        missed.is_empty(),
        "(own seat is human, units) that passed the house without attacking it: {missed:?}"
    );
}

/// A second building on the road is engaged too: the army's resumed march
/// (after the first diversion) still sees buildings in its sight.
#[test]
fn an_attack_move_army_engages_every_building_of_a_town_it_passes() {
    for human in [true, false] {
        let (mut w, ids, first) = march_past_house(human, 20);
        let second = w
            .insert_building(
                PlayerId(2),
                BuildingKind::House,
                aoe_core::TileRect::from_xywh(150, 50, 2, 2),
                true,
            )
            .unwrap();
        let mut hit = std::collections::BTreeSet::new();
        for _ in 0..12000 {
            w.advance();
            for id in &ids {
                if let Some(target) = w.unit(*id).and_then(|u| u.attack_target) {
                    hit.insert(target);
                }
            }
            if hit.len() == 2
                || w.unit(ids[0])
                    .is_none_or(|u| u.position.tile_floor().x > 200)
            {
                break;
            }
        }
        assert!(
            hit.contains(&first) && hit.contains(&second),
            "human={human}: attacked {hit:?} of {first:?} and {second:?}"
        );
    }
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

#[test]
fn raze_camp_siege_ignores_even_enemy_siege() {
    for kind in [UnitKind::BatteringRam, UnitKind::Trebuchet] {
        let mut w = wide_world();
        let own = PlayerId(0);
        let enemy = PlayerId(2);
        let id = w.spawn_kind(own, kind, center(40, 50)).unwrap();
        let guard = w
            .spawn_kind(enemy, UnitKind::BatteringRam, center(41, 50))
            .unwrap();
        let house = w
            .insert_building(
                enemy,
                BuildingKind::House,
                aoe_core::TileRect::from_xywh(46, 50, 2, 2),
                true,
            )
            .unwrap();
        w.issue_formation_move(own, &[id], Formation::Line, center(200, 50), false, true)
            .unwrap();
        for _ in 0..100 {
            w.advance();
            if w.unit(id).unwrap().attack_target.is_some() {
                break;
            }
        }
        assert_eq!(w.unit(id).unwrap().attack_target, Some(house), "{kind:?}");
        w.issue_attack(own, id, guard).unwrap();
        assert_eq!(w.unit(id).unwrap().attack_target, Some(guard));
    }
}

#[test]
fn raze_camp_siege_keeps_marching_past_units_alone() {
    for kind in [UnitKind::SiegeRam, UnitKind::Trebuchet] {
        let mut w = world();
        let own = PlayerId(0);
        let id = w.spawn_kind(own, kind, center(40, 50)).unwrap();
        let guard = w
            .spawn_kind(PlayerId(2), UnitKind::BatteringRam, center(46, 51))
            .unwrap();
        w.issue_attack_move(id, center(80, 50)).unwrap();
        let index = w.lookup[&id];
        w.retaliate(index, guard, &mut Vec::new());
        for _ in 0..2000 {
            let unit = w.unit(id).unwrap();
            assert_eq!(unit.attack_target, None, "{kind:?}");
            if unit.position.tile_floor().x > 55 {
                break;
            }
            w.advance();
        }
        assert!(w.unit(id).unwrap().position.tile_floor().x > 55, "{kind:?}");
    }
}

#[test]
fn raze_camp_idle_ram_escapes_instead_of_attacking_a_unit() {
    let mut w = world();
    let own = PlayerId(0);
    let at = center(40, 50);
    let ram = w.spawn_kind(own, UnitKind::BatteringRam, at).unwrap();
    w.issue_stance(own, &[ram], aoe_core::CombatStance::Aggressive)
        .unwrap();
    let enemy = w.spawn_militia(PlayerId(2), center(41, 50)).unwrap();
    w.retaliate(w.lookup[&ram], enemy, &mut Vec::new());
    for _ in 0..40 {
        w.advance();
        assert_eq!(w.unit(ram).unwrap().attack_target, None);
    }
    assert!(w.unit(ram).unwrap().position.x < at.x);
}
