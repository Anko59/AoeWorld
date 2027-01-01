use super::*;
use aoe_core::CombatStance;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn soldier() -> (GameWorld, EntityId, EntityId, EntityId) {
    let (mut w, v, castle) = setup();
    w.set_fog_disabled(true);
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(98, 100))
        .unwrap();
    w.issue_stance(PlayerId(0), &[id], CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 20);
    assert_eq!(w.vassal_controller(id), Some(v));
    (w, v, castle, id)
}

#[test]
fn a_loaded_vassal_leaves_the_soldier_his_owner_took_from_him() {
    let (mut saved, v, _, taken) = soldier();
    saved.issue_stop(PlayerId(0), taken).unwrap();
    let free = saved
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(98, 102))
        .unwrap();
    saved
        .issue_stance(PlayerId(0), &[free], CombatStance::NoAttack)
        .unwrap();
    let snapshot = saved.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    advance(&mut loaded, 100);
    assert_eq!(loaded.vassal_controller(free), Some(v), "he still recruits");
    assert_eq!(loaded.vassal_controller(taken), None);
}

#[test]
fn a_truce_ends_the_guards_fight_without_removing_him_from_duty() {
    let (mut w, vassal, _, guard) = soldier();
    let (ours, theirs) = (PlayerId(0), PlayerId(1));
    w.insert_building(
        theirs,
        BuildingKind::TownCenter,
        TileRect::from_xywh(195, 190, 4, 4),
        true,
    )
    .unwrap();
    let enemy = w.spawn_kind(theirs, UnitKind::Knight, at(99, 100)).unwrap();
    w.issue_stance(theirs, &[enemy], CombatStance::NoAttack)
        .unwrap();
    w.economy.stewards.automatic = true;
    w.issue_attack(ours, guard, enemy).unwrap();
    w.economy.stewards.automatic = false;
    w.advance();
    assert_eq!(w.vassal_controller(guard), Some(vassal));
    assert_eq!(w.unit(guard).unwrap().attack_target, Some(enemy));
    let hp = w.unit(enemy).unwrap().hp;
    w.agree_truce(ours, theirs, 150).unwrap();
    assert_eq!(w.unit(guard).unwrap().attack_target, None);
    advance(&mut w, 100);
    assert_eq!(w.vassal_controller(guard), Some(vassal));
    assert_eq!(w.movement_failure(guard), None);
    assert_eq!(w.unit(enemy).unwrap().hp, hp);
}

fn train_at_flag(w: &mut GameWorld, target: crate::RallyTarget) -> EntityId {
    let owner = PlayerId(0);
    w.set_human_seats(&[owner]);
    w.set_fog_disabled(true);
    let barracks = w
        .insert_building(
            owner,
            BuildingKind::Barracks,
            TileRect::from_xywh(104, 92, 3, 3),
            true,
        )
        .unwrap();
    w.issue_set_rally(owner, barracks, target).unwrap();
    w.issue_train(owner, barracks, UnitKind::Militia).unwrap();
    advance(w, 1500);
    w.units()
        .filter(|u| u.kind == UnitKind::Militia)
        .map(|u| u.id)
        .max()
        .unwrap()
}

fn reload(w: &GameWorld) -> GameWorld {
    let mut loaded = world();
    loaded.set_human_seats(&[PlayerId(0)]);
    let mut snapshot = w.snapshot([0; 32]).unwrap();
    // Exercise the same grouping pass as a campaign load with 450k records.
    snapshot.assemble_marching_files(&loaded);
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    loaded
}

#[test]
fn a_ground_flag_inside_a_castles_domain_remains_the_players_order() {
    let (mut w, v, _) = setup();
    let flag = at(99, 99);
    let man = train_at_flag(&mut w, crate::RallyTarget::Ground(flag));
    assert_eq!(
        w.unit(man).unwrap().position.tile_floor(),
        flag.tile_floor()
    );
    assert_eq!(w.vassal_controller(man), None);
    let neighbour = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(100, 99))
        .unwrap();
    w.issue_stance(PlayerId(0), &[neighbour], CombatStance::StandGround)
        .unwrap();
    let mut w = reload(&w);
    assert!(w.unit(neighbour).is_some());
    let captain = w
        .spawn_kind(PlayerId(0), UnitKind::Captain, at(96, 98))
        .unwrap();
    let other = w
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(100, 97))
        .unwrap();
    w.insert_building(
        PlayerId(1),
        BuildingKind::House,
        TileRect::from_xywh(195, 190, 2, 2),
        true,
    )
    .unwrap();
    muster::theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &muster::line(114, 88, 3),
    );
    muster::seconds(&mut w, 10);
    assert!(w.vassal_status(v).unwrap().alert);
    assert_eq!(w.vassal_status(v).unwrap().responding, 0);
    assert_eq!(w.economy.captains.armies[&captain].destination, None);
    assert_eq!(w.vassal_controller(other), None);
    assert_eq!(w.vassal_controller(man), None);
    assert_eq!(w.captain_of(man), None);
    let guard = w.unit(man).unwrap();
    assert_eq!(guard.position.tile_floor(), flag.tile_floor());
    assert_eq!(guard.stance, CombatStance::StandGround);
    assert!(!guard.moving && !guard.planning);
}

#[test]
fn rallying_to_the_castle_assigns_its_guard_until_the_player_takes_him_back() {
    let (mut w, v, castle) = setup();
    w.set_human_seats(&[PlayerId(0)]);
    let first = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(96, 93))
        .unwrap();
    let man = train_at_flag(&mut w, crate::RallyTarget::Building(castle));
    assert_ne!(first, man);
    assert_eq!(w.vassal_controller(man), Some(v));
    let mut w = reload(&w);
    assert_eq!(w.vassal_controller(first), None);
    assert_eq!(w.vassal_controller(man), Some(v));
    w.issue_stop(PlayerId(0), man).unwrap();
    advance(&mut w, 100);
    assert_eq!(w.vassal_controller(man), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn castle_assignments_agree_at_one_and_four_workers() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, v, castle) = setup();
                let man = train_at_flag(&mut w, crate::RallyTarget::Building(castle));
                assert_eq!(w.vassal_controller(man), Some(v));
                w.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn a_full_castle_leaves_the_next_recruit_at_the_flag_until_a_place_opens() {
    let (mut w, v, castle) = setup();
    let owner = PlayerId(0);
    w.set_human_seats(&[owner]);
    for i in 0..6 {
        w.insert_building(
            owner,
            BuildingKind::House,
            TileRect::from_xywh(10 + 3 * i, 10, 2, 2),
            true,
        )
        .unwrap();
    }
    let guards = muster::ours(&mut w, UnitKind::Knight, &muster::line(82, 82, 20));
    for &guard in &guards {
        assert!(w.assign_castle_guard(v, guard));
    }
    let spare = train_at_flag(&mut w, crate::RallyTarget::Building(castle));
    let mut w = reload(&w);
    assert_eq!(w.vassal_controller(spare), None);
    assert_eq!(w.unit(spare).unwrap().stance, CombatStance::StandGround);
    for &guard in &guards {
        assert_eq!(w.vassal_controller(guard), Some(v));
    }
    w.issue_stop(owner, guards[0]).unwrap();
    let barracks = w
        .player_buildings_of(owner, BuildingKind::Barracks)
        .next()
        .unwrap()
        .id;
    w.issue_train(owner, barracks, UnitKind::Militia).unwrap();
    advance(&mut w, 1500);
    let next = w
        .units()
        .find(|u| u.kind == UnitKind::Militia && u.id != spare)
        .unwrap();
    assert_eq!(w.vassal_controller(next.id), Some(v));
    assert_eq!(w.vassal_controller(spare), None);
    assert_eq!(w.vassal_controller(guards[0]), None);

    let second = w.spawn_kind(owner, UnitKind::Vassal, at(89, 92)).unwrap();
    w.issue_garrison(owner, second, castle).unwrap();
    advance(&mut w, 10);
    w.issue_train(owner, barracks, UnitKind::Militia).unwrap();
    advance(&mut w, 1500);
    let last = w
        .units()
        .filter(|u| u.kind == UnitKind::Militia)
        .map(|u| u.id)
        .max()
        .unwrap();
    assert_eq!(w.vassal_controller(last), Some(second));
    assert_eq!(w.vassal_controller(spare), None);
}

#[test]
fn a_distant_guard_keeps_his_route_to_the_accessible_castle_entrance() {
    distant_guards(1);
}

#[test]
fn simultaneous_guards_keep_their_spacing_slots_on_the_accessible_side() {
    distant_guards(8);
}

fn divide_castle(w: &mut GameWorld) {
    // The usual stand-down destination is south of this wall.
    for x in 0..256 {
        w.insert_building(
            muster::US,
            BuildingKind::PalisadeWall,
            TileRect::from_xywh(x, 94, 1, 1),
            true,
        )
        .unwrap();
    }
}

fn distant_guards(count: i32) {
    let (mut w, vassal, castle) = setup();
    let owner = PlayerId(0);
    w.set_human_seats(&[owner]);
    w.set_fog_disabled(true);
    divide_castle(&mut w);
    for i in 0..count {
        w.insert_building(
            owner,
            BuildingKind::House,
            TileRect::from_xywh(10 + 3 * i, 10, 2, 2),
            true,
        )
        .unwrap();
        // All the men aim for the same north-east corner.
        let barracks = w
            .insert_building(
                owner,
                BuildingKind::Barracks,
                TileRect::from_xywh(101 + 5 * i, 12, 3, 3),
                true,
            )
            .unwrap();
        w.issue_set_rally(owner, barracks, crate::RallyTarget::Building(castle))
            .unwrap();
        w.issue_train(owner, barracks, UnitKind::Militia).unwrap();
    }
    advance(&mut w, 2500);
    let guards: Vec<_> = w.units().filter(|u| u.kind == UnitKind::Militia).collect();
    assert_eq!(guards.len(), count as usize);
    for guard in guards {
        assert_eq!(w.vassal_controller(guard.id), Some(vassal));
        let tile = guard.position.tile_floor();
        if count == 1 {
            assert!(
                crate::game_world::economy::placement::adjacent(
                    w.building(castle).unwrap().footprint,
                    tile
                ),
                "{guard:?}"
            );
        }
        assert!(
            (86..=98).contains(&tile.x) && (85..94).contains(&tile.y),
            "{guard:?}"
        );
    }
}

#[test]
fn a_loaded_sortie_returns_when_the_raid_ends_before_the_next_visit() {
    let (mut w, vassal) = muster::keep();
    w.set_human_seats(&[muster::US]);
    check_recall(w, vassal, false);
}

#[test]
fn a_loaded_sortie_returns_to_the_reachable_side_of_a_divided_castle() {
    let (mut w, vassal) = muster::keep();
    w.set_human_seats(&[muster::US]);
    divide_castle(&mut w);
    check_recall(w, vassal, true);
}

fn check_recall(mut w: GameWorld, vassal: EntityId, divided: bool) {
    let guards = muster::ours(&mut w, UnitKind::Militia, &muster::line(98, 86, 8));
    for &id in &guards {
        assert!(w.assign_castle_guard(vassal, id));
    }
    let raid = muster::theirs(
        &mut w,
        UnitKind::Militia,
        CombatStance::NoAttack,
        &muster::line(114, 90, 3),
    );
    for _ in 0..500 {
        w.advance();
        if w.castle_guards().iter().any(|&(_, _, out)| out)
            && (!divided || guards.iter().any(|&id| muster::east(&w, id) > 12))
        {
            break;
        }
    }
    if divided {
        assert!(guards.iter().any(|&id| muster::east(&w, id) > 12));
    }
    let before = w.castle_guards();
    assert!(before.iter().any(|&(_, _, out)| out));
    let mut loaded = reload(&w);
    assert_eq!(loaded.castle_guards(), before);
    // Campaign loading can group the raiders. Deploy their files so the
    // individual delete order reaches all three original soldiers.
    for &id in &raid {
        loaded.deploy_file(id);
    }
    loaded.issue_delete(muster::THEM, &raid).unwrap();
    muster::seconds(&mut loaded, 30);
    for id in guards {
        assert_eq!(loaded.vassal_controller(id), Some(vassal));
        assert!(muster::east(&loaded, id) <= 10);
        if divided {
            assert!(loaded.unit(id).unwrap().position.tile_floor().y < 94);
        }
    }
}

#[test]
fn pending_guard_recall_changes_the_hash_without_a_raid_destination() {
    fn hash(out: bool) -> [u8; 32] {
        let (mut w, vassal) = muster::keep();
        w.set_human_seats(&[muster::US]);
        let guard = muster::ours(&mut w, UnitKind::Militia, &[(105, 92)])[0];
        w.restore_castle_guard(vassal, guard, out);
        assert_eq!(w.castle_guards(), [(guard, vassal, out)]);
        w.canonical_hash()
    }
    assert_ne!(hash(true), hash(false));
}

#[test]
fn a_wolf_hunt_postpones_the_recall_of_a_guard_out_on_a_raid() {
    let (mut w, vassal) = muster::keep();
    w.set_human_seats(&[muster::US]);
    let guard = muster::ours(&mut w, UnitKind::Knight, &[(105, 92)])[0];
    w.restore_castle_guard(vassal, guard, true);
    let wolf = w
        .spawn_animal(crate::AnimalKind::Wolf, at(107, 92))
        .unwrap();
    w.economy.stewards.automatic = true;
    w.vassal_defend(
        vassal,
        &[w.unit(guard).unwrap()],
        &[(wolf, guard)],
        &mut Vec::new(),
    );
    assert_eq!(w.castle_guards(), [(guard, vassal, true)]);
    w.remove_animals(crate::AnimalKind::Wolf);
    w.vassal_defend(vassal, &[w.unit(guard).unwrap()], &[], &mut Vec::new());
    w.economy.stewards.automatic = false;
    assert_eq!(w.castle_guards(), [(guard, vassal, false)]);
    muster::seconds(&mut w, 30);
    assert!(muster::east(&w, guard) <= 5);
}
