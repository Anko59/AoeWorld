use super::*;
use crate::{BuildingKind, Goal, Intent, NavyGoal, OfficeRank};

fn dock(world: &mut GameWorld, water: TileCoord) -> EntityId {
    world
        .insert_building(
            PlayerId(0),
            BuildingKind::Dock,
            TileRect::from_xywh(water.x - 3, water.y - 1, 3, 3),
            true,
        )
        .unwrap()
}

#[test]
fn navy_scouts_share_a_counted_fleet_on_the_owners_threat_map() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let harbor = dock(&mut world, water);
    let scout = ship(&mut world, UnitKind::Galley, water, 0);
    let enemy = PlayerId(1);
    let targets = [1, 2].map(|dy| {
        ship(
            &mut world,
            UnitKind::Galley,
            TileCoord::new(water.x + 3, water.y + dy),
            1,
        )
    });
    world
        .issue_stance(enemy, &targets, aoe_core::CombatStance::NoAttack)
        .unwrap();
    let player = PlayerId(0);
    world
        .issue_stance(player, &[scout], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let admiral = world.appoint_navy(player, harbor, &[scout]).unwrap();
    assert!(world.issue_navy_intent(
        player,
        admiral,
        Intent::ongoing(Goal::Navy(NavyGoal::Scout { radius: 5 }), water),
    ));
    let ticks = world.config().tick_hz * 6;
    advance(&mut world, ticks);
    let area = TileRect::from_xywh(water.x - 6, water.y - 6, 20, 20);
    let total: u32 = world
        .civic_intelligence(player, area)
        .contacts
        .into_iter()
        .filter(|sighting| {
            sighting.kind == crate::IntelContactKind::Fleet && sighting.player == enemy
        })
        .map(|sighting| sighting.size)
        .sum();
    assert_eq!(total, 2);
    assert!(world.civic_intelligence(enemy, area).contacts.is_empty());
}

#[test]
fn a_patrol_selection_appoints_the_warships_at_their_dock() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let harbor = dock(&mut world, water);
    let galley = ship(&mut world, UnitKind::Galley, water, 0);
    let second = TileCoord::new(water.x + 2, water.y + 2);
    let fire = ship(&mut world, UnitKind::FireGalley, second, 0);
    let fishing = ship(
        &mut world,
        UnitKind::FishingShip,
        TileCoord::new(water.x + 2, water.y + 4),
        0,
    );
    let center = at(TileCoord::new(water.x + 10, water.y + 2));

    assert!(!world.issue_navy_patrol_selection(PlayerId(0), &[galley, fishing], center));
    assert!(world.office_held_by(OfficeRank::Captain, galley).is_none());
    assert!(world.issue_navy_patrol_selection(PlayerId(0), &[galley, fire], center));

    let admiral = world.office_held_by(OfficeRank::Admiral, harbor).unwrap();
    for id in [galley, fire] {
        let captain = world.office_held_by(OfficeRank::Captain, id).unwrap();
        assert_eq!(
            captain.intent(world.tick().0).unwrap().at,
            center.tile_floor()
        );
        assert_eq!(
            world.office(captain.parent.unwrap()).unwrap().parent,
            Some(admiral.id)
        );
    }
    assert!(world.office_held_by(OfficeRank::Captain, fishing).is_none());
}

#[test]
fn a_patrol_selection_requires_every_ship_to_be_near_one_dock() {
    let mut world = coast();
    let (_, water) = bank(&world);
    dock(&mut world, water);
    let inside = TileCoord::new(water.x + 4, water.y);
    let outside = TileCoord::new(water.x + 40, water.y);
    let near = ship(&mut world, UnitKind::Galley, inside, 0);
    let far = ship(&mut world, UnitKind::Galley, outside, 0);
    let player = PlayerId(0);
    let target = at(TileCoord::new(inside.x + 5, inside.y));
    for pair in [[near, far], [far, near]] {
        assert!(!world.issue_navy_patrol_selection(player, &pair, target));
    }
    for id in [near, far] {
        assert!(world.office_held_by(OfficeRank::Captain, id).is_none());
    }
}

#[test]
fn reassigning_a_flagship_leaves_unselected_ships_with_their_original_dock() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let first_dock = dock(&mut world, water);
    let second_dock = dock(&mut world, TileCoord::new(water.x, water.y + 24));
    let player = PlayerId(0);
    let [lead, wing, reserve] = [2, 4, 6].map(|offset| {
        ship(
            &mut world,
            UnitKind::Galley,
            TileCoord::new(water.x + offset, water.y + 2),
            0,
        )
    });
    let old = world
        .appoint_navy(player, first_dock, &[lead, wing, reserve])
        .unwrap();
    let new = world
        .appoint_navy(player, second_dock, &[lead, wing])
        .unwrap();
    for (ship, expected) in [(lead, new), (wing, new), (reserve, old)] {
        let captain = world.office_held_by(OfficeRank::Captain, ship).unwrap();
        let flotilla = world.office(captain.parent.unwrap()).unwrap();
        assert_eq!(flotilla.parent, Some(expected));
    }
}

#[test]
fn a_dock_admiral_sends_a_warship_on_patrol_and_fishing_stays_with_the_economy() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let harbor = dock(&mut world, water);
    let start = TileCoord::new(water.x + 3, water.y);
    let galley = ship(&mut world, UnitKind::Galley, start, 0);
    let boat = ship(
        &mut world,
        UnitKind::FishingShip,
        TileCoord::new(water.x + 1, water.y + 4),
        0,
    );
    assert!(world.appoint_navy(PlayerId(0), harbor, &[boat]).is_err());
    let admiral = world.appoint_navy(PlayerId(0), harbor, &[galley]).unwrap();
    let center = TileCoord::new(water.x + 10, water.y);
    assert!(world.issue_navy_intent(
        PlayerId(0),
        admiral,
        Intent {
            goal: Goal::Navy(NavyGoal::Control { radius: 5 }),
            at: center,
            priority: 1,
            deadline: None,
        },
    ));
    advance(&mut world, 400);
    let captain = world.office_held_by(OfficeRank::Captain, galley).unwrap();
    let commodore = world.office(captain.parent.unwrap()).unwrap();
    assert_eq!(commodore.id.rank, OfficeRank::Commodore);
    assert_eq!(commodore.parent, Some(admiral));
    assert_eq!(
        world
            .office(admiral)
            .unwrap()
            .last_report
            .as_ref()
            .unwrap()
            .strength,
        1
    );
    assert_ne!(world.unit(galley).unwrap().position, at(start));
    assert!(world.office_held_by(OfficeRank::Captain, boat).is_none());
    let manual = at(TileCoord::new(water.x + 3, water.y + 16));
    world.with_order_issuer(crate::OrderIssuer::Player, |world| {
        world.issue_move(galley, manual).unwrap();
    });
    advance(&mut world, 400);
    assert!(world.office_held_by(OfficeRank::Captain, galley).is_none());
    assert_eq!(world.unit(galley).unwrap().position, manual);
}

#[test]
fn a_ferry_lands_the_general_and_soldier_with_the_same_army_intent() {
    let mut world = super::crossing::river();
    let (west, west_water, _, east) = super::crossing::banks(&world);
    let harbor = dock(&mut world, TileCoord::new(west_water.x, west_water.y + 5));
    let transport = ship(&mut world, UnitKind::TransportShip, west_water, 0);
    let soldier = world.spawn_militia(PlayerId(0), at(west)).unwrap();
    let front = TileCoord::new(west.x - 3, west.y + 2);
    let general = world
        .spawn_kind(PlayerId(0), UnitKind::General, at(front))
        .unwrap();
    advance(&mut world, 60);
    assert_eq!(world.general_controller(soldier), Some(general));
    let march = TileCoord::new(east.x + 12, east.y);
    world
        .issue_player_formation_move(
            PlayerId(0),
            &[general],
            aoe_core::Formation::Line,
            at(march),
            false,
            false,
        )
        .unwrap();
    let army = world.office_held_by(OfficeRank::General, general).unwrap();
    let army_office = army.id;
    let before = army.intent(world.tick().0).unwrap().goal;
    let admiral = world
        .appoint_navy(PlayerId(0), harbor, &[transport])
        .unwrap();
    assert!(world.issue_navy_intent(
        PlayerId(0),
        admiral,
        Intent {
            goal: Goal::Navy(NavyGoal::Ferry {
                army: army_office,
                from: west
            }),
            at: east,
            priority: 1,
            deadline: None,
        },
    ));
    for _ in 0..800 {
        world.advance();
        if world.transport_cargo(transport).len() == 2 {
            break;
        }
    }
    assert_eq!(world.transport_cargo(transport).len(), 2);
    assert_eq!(
        world
            .office(army_office)
            .unwrap()
            .intent(world.tick().0)
            .unwrap()
            .goal,
        before
    );
    let (mut world, report) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&world, super::crossing::river());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    let mut crossed = false;
    for _ in 0..1_400 {
        world.advance();
        if [general, soldier].into_iter().all(|id| {
            world
                .unit(id)
                .is_some_and(|unit| unit.hp > 0 && unit.position.tile_floor().x >= east.x)
        }) && world.transport_cargo(transport).is_empty()
        {
            crossed = true;
            break;
        }
    }
    assert!(crossed, "the assigned army reached the far bank");
    world.advance();
    assert_eq!(world.general_controller(soldier), Some(general));
    assert_eq!(
        world
            .office(army_office)
            .unwrap()
            .intent(world.tick().0)
            .unwrap()
            .goal,
        before
    );
    assert_eq!(world.navy_passengers_landed(), 2);
    let (restored, _) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&world, super::crossing::river());
    assert_eq!(restored.navy_passengers_landed(), 2);
}

#[test]
fn a_captains_direct_hold_leaves_the_army_free_until_it_expires() {
    let mut world = super::crossing::river();
    let (west, water, _, east) = super::crossing::banks(&world);
    let player = PlayerId(0);
    let harbor = dock(&mut world, TileCoord::new(water.x, water.y + 5));
    let transport = ship(&mut world, UnitKind::TransportShip, water, 0);
    let general = world
        .spawn_kind(player, UnitKind::General, at(west))
        .unwrap();
    let army = world
        .office_held_by(OfficeRank::General, general)
        .unwrap()
        .id;
    let admiral = world.appoint_navy(player, harbor, &[transport]).unwrap();
    let captain = world
        .office_held_by(OfficeRank::Captain, transport)
        .unwrap()
        .id;
    let second = world.config().tick_hz;
    let mut hold = Intent::ongoing(Goal::Navy(NavyGoal::Hold), water);
    hold.deadline = Some(world.tick().0 + 6 * u64::from(second));
    assert!(world.issue_navy_intent(player, captain, hold));
    assert!(world.issue_navy_intent(
        player,
        admiral,
        Intent::ongoing(Goal::Navy(NavyGoal::Ferry { army, from: west }), east),
    ));
    advance(&mut world, 5 * second);
    assert!(world.transport_cargo(transport).is_empty());
    assert!(!world.navy_ferry_holds(general));
    for _ in 0..800 {
        world.advance();
        if world.navy_passengers_landed() == 1 {
            break;
        }
    }
    assert_eq!(world.navy_passengers_landed(), 1);
    assert!(!world.navy_ferry_holds(general));
}

#[test]
fn a_damaged_captain_pays_for_dock_repairs_and_resumes_patrol() {
    let mut world = coast();
    world
        .place_town_center(PlayerId(0), TileCoord::new(10, 10))
        .unwrap();
    let (_, water) = bank(&world);
    let harbor = dock(&mut world, water);
    let center = TileCoord::new(water.x + 12, water.y + 2);
    let galley = ship(&mut world, UnitKind::Galley, center, 0);
    let attacker = ship(
        &mut world,
        UnitKind::Galley,
        TileCoord::new(center.x + 15, center.y),
        1,
    );
    let admiral = world.appoint_navy(PlayerId(0), harbor, &[galley]).unwrap();
    let wood = 48;
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .wood = wood;
    world.resolve_hit(
        (attacker, PlayerId(1)),
        galley,
        16,
        0,
        crate::DamageKind::Pierce,
        &mut Vec::new(),
    );
    let damaged = world.unit(galley).unwrap().hp;
    assert!(damaged < world.unit(galley).unwrap().max_hp);
    assert!(world.issue_navy_intent(
        PlayerId(0),
        admiral,
        Intent {
            goal: Goal::Navy(NavyGoal::Control { radius: 5 }),
            at: center,
            priority: 1,
            deadline: None,
        }
    ));
    let mut at_dock = false;
    let mut returned = false;
    for _ in 0..1_200 {
        world.advance();
        let unit = world.unit(galley).unwrap();
        let position = unit.position.tile_floor();
        at_dock |= position.x.abs_diff(water.x) <= 1 && position.y.abs_diff(water.y) <= 3;
        if at_dock && unit.hp == unit.max_hp && position.x.abs_diff(center.x) <= 3 {
            returned = true;
            break;
        }
    }
    assert!(
        returned,
        "the ship repaired at the Dock and returned to the patrol zone"
    );
    assert!(world.player_economy(PlayerId(0)).unwrap().stockpile.wood < wood);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn navy_office_replay_agrees_at_one_and_four_workers() {
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let player = PlayerId(0);
                let mut world = coast();
                let (_, water) = bank(&world);
                let harbor = dock(&mut world, water);
                let ships: Vec<_> = (0..2 * crate::game_world::parallel::SHARD as i32)
                    .map(|index| {
                        let tile = TileCoord::new(
                            water.x + 4 + 2 * (index % 16),
                            water.y + 2 * (index / 16),
                        );
                        ship(&mut world, UnitKind::Galley, tile, 0)
                    })
                    .collect();
                let admiral = world.appoint_navy(player, harbor, &ships).unwrap();
                let goal = TileCoord::new(water.x + 20, water.y + 16);
                assert!(world.issue_navy_intent(
                    player,
                    admiral,
                    Intent::ongoing(Goal::Navy(NavyGoal::Control { radius: 16 }), goal),
                ));
                advance(&mut world, 120);
                let strength = world
                    .office(admiral)
                    .unwrap()
                    .last_report
                    .as_ref()
                    .unwrap()
                    .strength;
                assert_eq!(strength as usize, ships.len());
                world.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}
#[test]
fn a_captain_reports_only_contacts_inside_its_own_sight() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let harbor = dock(&mut world, water);
    let player = PlayerId(0);
    let start = TileCoord::new(water.x + 4, water.y);
    let observer = ship(&mut world, UnitKind::Galley, start, 0);
    let (_, center, radius) = world.unit_observer(&world.unit(observer).unwrap()).unwrap();
    let reach = i32::from(radius);
    let corner = TileCoord::new(center.x + reach, center.y + reach);
    let enemy = ship(&mut world, UnitKind::Galley, corner, 1);
    let ally = ship(
        &mut world,
        UnitKind::Galley,
        TileCoord::new(corner.x, corner.y + 2),
        0,
    );
    world
        .issue_stance(player, &[observer, ally], aoe_core::CombatStance::NoAttack)
        .unwrap();
    world
        .issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    assert!(world.unit_visible_to(player, enemy));
    world.appoint_navy(player, harbor, &[observer]).unwrap();
    advance(&mut world, 20);
    let report = |world: &GameWorld| {
        world
            .office_held_by(OfficeRank::Captain, observer)
            .unwrap()
            .last_report
            .as_ref()
            .unwrap()
            .threat
    };
    assert_eq!(
        report(&world),
        None,
        "the allied observer is outside the Captain's disc"
    );

    let close = TileCoord::new(center.x + reach / 2, center.y);
    world.issue_move(enemy, at(close)).unwrap();
    for _ in 0..120 {
        world.advance();
        if let Some(sight) = report(&world) {
            assert_eq!(sight.seen, world.tick().0);
            assert_eq!(sight.at, world.unit(enemy).unwrap().position.tile_floor());
            let dx = center.x - sight.at.x;
            let dy = center.y - sight.at.y;
            assert!(dx * dx + dy * dy <= reach * reach);
            return;
        }
    }
    panic!("the Captain never reported the enemy after it entered view");
}
