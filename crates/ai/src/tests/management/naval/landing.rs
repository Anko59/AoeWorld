//! Play the transport manager over a fog-filtered test view and apply its
//! orders to real ships, passengers, combat and construction.
use super::Sent;
use super::*;
use crate::play::naval::landing;
use crate::tests::management::castle_stock;
use aoe_core::{PlayerId, WorldPosition};
use aoe_sdk::{Order, TileCoord, Visibility};
use aoe_simulation::GameWorld;

fn decide(realm: &mut Kingdom) {
    landing::step(&mut realm.ctx()).unwrap();
}

fn sea(attack: bool) -> Kingdom {
    let kind = if attack {
        UnitKind::Militia
    } else {
        UnitKind::Villager
    };
    let mut units: Vec<_> = (1..=12).map(|id| unit_of(id, kind, (53, 50))).collect();
    let mut ship = unit_of(101, UnitKind::TransportShip, (59, 50));
    // Exercise a ship smaller than the available crew in the scripted voyages.
    ship.transport_capacity = 8;
    units.push(ship);
    let mut world = river_world(Some(units), vec![dock(0)], 100);
    world.economy = Some(castle_stock((500, 1000, 500, 500), 13, 30));
    world.passable_fn = Some(Box::new(|(x, _)| Some(!(56..=135).contains(&x))));
    world.route_fn = Some(Box::new(|a, b| {
        ((a.0 < 56) == (b.0 < 56)).then_some(vec![a, b])
    }));
    if attack {
        world
            .enemies
            .push(enemy(201, UnitKind::Villager, (141, 50)));
    }
    scene(world)
}

fn position(at: TileCoord) -> WorldPosition {
    WorldPosition::from_tile_center(at).unwrap()
}

fn crossing(attack: bool) {
    let (mut world, west, east, row) = GameWorld::landing_fixture();
    let me = PlayerId(0);
    assert!(east - west > 80, "banks {west}..{east}");
    let ship = world
        .spawn_kind(
            me,
            aoe_simulation::UnitKind::TransportShip,
            position(TileCoord::new(west + 1, row)),
        )
        .unwrap();
    for i in 0..12 {
        let kind = if attack {
            aoe_simulation::UnitKind::Militia
        } else {
            aoe_simulation::UnitKind::Villager
        };
        world
            .spawn_kind(
                me,
                kind,
                position(TileCoord::new(west - 1 - i % 3, row - 2 + i / 3)),
            )
            .unwrap();
    }
    let enemy_id = attack.then(|| {
        world
            .spawn_villager(PlayerId(1), position(TileCoord::new(east + 6, row)))
            .unwrap()
    });
    // Attack an already scouted enemy. For settlement reveal only the
    // observed sailing lane, keeping the actual construction fog checks.
    world.set_fog_disabled(attack);
    let mut realm = sea(attack);
    realm.world.size = (257, 257);
    realm.world.tick_hz = world.config().tick_hz;
    realm.world.buildings = vec![building(0, BuildingKind::TownCenter, (64, 126))];
    realm.world.passable_fn = Some(Box::new(move |(x, _)| Some(x <= west || x >= east)));
    realm.world.route_fn = Some(Box::new(move |a, b| {
        ((a.0 <= west) == (b.0 <= west)).then_some(vec![a, b])
    }));
    realm.world.site_fn = Some(Box::new(move |_, _, _, _| Some((east, row - 2))));
    realm.world.enemies = enemy_id
        .into_iter()
        .map(|id| enemy(id.0, UnitKind::Villager, (east + 6, row)))
        .collect();
    let mut sent = 0;
    let mut built = None;
    let mut attacked = false;
    let mut scouted = false;
    for _ in 0..1200 {
        realm.world.tick = world.tick().0;
        realm.world.units = world
            .units()
            .filter(|u| u.player == me && u.hp > 0 && !world.transport_cargo(ship).contains(&u.id))
            .map(|u| {
                let tile = u.position.tile_floor();
                Unit {
                    moving: u.moving || u.planning,
                    cargo_count: world.transport_cargo(u.id).len() as u8,
                    transport_capacity: if u.id == ship {
                        world.transport_capacity(me)
                    } else {
                        0
                    },
                    ..unit_of(
                        u.id.0,
                        UnitKind::from_code(u.kind as u16).unwrap(),
                        (tile.x, tile.y),
                    )
                }
            })
            .collect();
        if built.is_none() && !attacked {
            if !attack {
                let known: Vec<_> = (0..257)
                    .map(|x| {
                        world.visibility(me, TileCoord::new(x, row))
                            != aoe_simulation::TileVisibility::Unexplored
                    })
                    .collect();
                realm.world.visibility_fn = Some(Box::new(move |(x, y)| {
                    if y == row && known.get(x as usize) == Some(&true) {
                        Visibility::Explored
                    } else {
                        Visibility::Unexplored
                    }
                }));
            }
            decide(&mut realm);
            let orders = realm.tape().orders();
            for order in &orders[sent..] {
                match order {
                    Order::Load { units, transport } => {
                        world.issue_load(me, units, *transport).unwrap()
                    }
                    Order::Move { unit, to } => {
                        assert_eq!(*unit, ship);
                        if world.transport_cargo(ship).is_empty() {
                            assert!(!attack);
                            assert_ne!(
                                world.visibility(me, *to),
                                aoe_simulation::TileVisibility::Unexplored
                            );
                            scouted = true;
                        } else {
                            assert_eq!(world.transport_cargo(ship).len(), 12);
                        }
                        world.issue_move(ship, position(*to)).unwrap();
                    }
                    Order::Unload { transport, to } => {
                        assert_eq!(world.transport_cargo(ship).len(), 12);
                        assert_eq!(to.x, east);
                        world.issue_unload(me, *transport, *to).unwrap();
                        assert!(world.transport_cargo(ship).is_empty());
                    }
                    Order::Build {
                        builders,
                        kind,
                        origin,
                    } => {
                        assert_eq!(*kind, BuildingKind::TownCenter);
                        assert_eq!(builders.len(), 12);
                        built = Some(
                            world
                                .issue_build(
                                    me,
                                    builders,
                                    aoe_simulation::BuildingKind::TownCenter,
                                    *origin,
                                    false,
                                )
                                .unwrap(),
                        );
                        assert_eq!(world.counters()["settlements_founded_overseas"], 0);
                    }
                    Order::FormationMove {
                        units,
                        formation,
                        to,
                        queued,
                        attack_move,
                    } => {
                        assert!(*attack_move && to.x > east);
                        assert_eq!(units.len(), 12);
                        world
                            .issue_formation_move(
                                me,
                                units,
                                *formation,
                                position(*to),
                                *queued,
                                *attack_move,
                            )
                            .unwrap();
                        attacked = true;
                    }
                    other => panic!("unexpected order {other:?}"),
                }
            }
            sent = orders.len();
        }
        for _ in 0..10 {
            world.advance();
        }
        if built.is_some_and(|id| world.building(id).is_some_and(|b| b.is_complete()))
            || enemy_id.is_some_and(|id| world.unit(id).is_none_or(|u| u.hp == 0))
        {
            break;
        }
    }
    let counters = world.counters();
    assert_eq!(
        counters["transports_loaded"],
        1,
        "{:?}",
        realm.tape().orders()
    );
    assert_eq!(counters["units_landed"], 12);
    assert_eq!(counters["soldiers_landed"], if attack { 12 } else { 0 });
    assert_eq!(counters["villagers_landed"], if attack { 0 } else { 12 });
    assert_eq!(counters["settlements_founded_overseas"], u64::from(!attack));
    if let Some(id) = enemy_id {
        assert!(attacked && world.unit(id).is_none_or(|u| u.hp == 0));
    } else {
        assert!(scouted);
        let town = world.building(built.unwrap()).unwrap();
        assert!(town.is_complete() && town.footprint.min.x >= east);
    }
}

#[test]
fn carry_twelve_soldiers_over_wide_water_and_defeat_an_enemy() {
    crossing(true);
}

#[test]
fn carry_twelve_villagers_over_wide_water_and_finish_a_town_center() {
    crossing(false);
}

#[test]
fn refused_boarding_releases_the_crew_and_backs_off() {
    let mut realm = sea(true);
    decide(&mut realm);
    let refused = crate::tests::fake::order_result(1, aoe_sdk::CommandResult::RejectedUnreachable);
    crate::brain::absorb(&mut realm.ctx_with(&[refused]));
    decide(&mut realm);
    assert!(realm.board.expedition.is_none());
    decide(&mut realm);
    assert_eq!(realm.tape().orders().len(), 1);
}

#[test]
fn blocked_beach_returns_cargo_to_a_dry_home_bank() {
    for ford in [None, Some((136, 51))] {
        let mut realm = sea(false);
        decide(&mut realm);
        realm.world.units.last_mut().unwrap().cargo_count = 8;
        decide(&mut realm);
        realm.world.tick += realm.ticks(65);
        realm.world.units.last_mut().unwrap().x = 135;
        decide(&mut realm);
        realm.world.ford = ford;
        realm.world.passable_fn = Some(Box::new(move |t| Some(Some(t) == ford || t.0 < 56)));
        let refused =
            crate::tests::fake::order_result(3, aoe_sdk::CommandResult::RejectedUnreachable);
        crate::brain::absorb(&mut realm.ctx_with(&[refused]));
        decide(&mut realm);
        let (_, berth) = *realm.tape().orders().moves().last().unwrap();
        assert_eq!(berth.0, 56);
        let ship = realm.world.units.last_mut().unwrap();
        (ship.x, ship.y) = berth;
        realm.world.tick += realm.ticks(6);
        decide(&mut realm);
        assert!(
            matches!(realm.tape().orders().last(), Some(Order::Unload { to, .. }) if to.x == 55)
        );
        realm.world.units.last_mut().unwrap().cargo_count = 0;
        decide(&mut realm);
        realm.world.tick += realm.ticks(6);
        decide(&mut realm);
        assert!(realm.board.expedition.is_none());
    }
}
