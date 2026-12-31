//! A Steward repairs what is damaged in its domain with its own villagers.
use super::*;
use crate::game_world::economy::WorkTarget;

const P0: PlayerId = PlayerId(0);

/// A Steward in its Town Center with `villagers` around it.
fn domain(villagers: i32) -> (GameWorld, EntityId, EntityId) {
    let (mut w, town) = setup();
    for i in 0..villagers {
        let tile = TileCoord::new(84 + i % 5, 84 + i / 5);
        w.spawn_villager(P0, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    w.issue_train(P0, town, UnitKind::Steward).unwrap();
    let ticks = 60 * w.config().tick_hz + 20;
    advance(&mut w, ticks);
    let steward = w
        .building(town)
        .unwrap()
        .garrison
        .iter()
        .find(|g| g.unit.kind == UnitKind::Steward)
        .map(|g| g.unit.id)
        .unwrap();
    let off = settings(crate::StewardSettings::default().weights, 100, false);
    w.issue_steward_settings(P0, steward, off).unwrap();
    (w, town, steward)
}

fn built(w: &mut GameWorld, kind: BuildingKind, x: i32, y: i32) -> EntityId {
    let rules = kind.rules();
    let ground = aoe_core::TileRect::from_xywh(x, y, rules.side, rules.depth);
    w.insert_building(P0, kind, ground, true).unwrap()
}

fn damage(w: &mut GameWorld, id: EntityId) {
    let b = w.building_mut(id).unwrap();
    b.hp = b.max_hp / 2;
    w.note_works_damage(id);
}

fn whole(w: &GameWorld, id: EntityId) -> bool {
    w.building(id).is_some_and(|b| b.hp == b.max_hp)
}

fn minutes(w: &mut GameWorld, count: u32) {
    let ticks = count * 60 * w.config().tick_hz;
    advance(w, ticks);
}

#[test]
fn seats_walls_and_houses_are_repaired_and_paid_for() {
    let (mut w, town, _) = domain(20);
    let damaged = [
        town,
        built(&mut w, BuildingKind::Castle, 105, 105),
        built(&mut w, BuildingKind::StoneWall, 80, 96),
        built(&mut w, BuildingKind::House, 100, 80),
    ];
    for id in damaged {
        damage(&mut w, id);
    }
    let before = w.player_economy(P0).unwrap().stockpile.stone;
    minutes(&mut w, 30);
    for id in damaged {
        let b = w.building(id).unwrap();
        let crew: Vec<_> = w
            .economy
            .builders
            .iter()
            .filter(|(_, task)| task.building == id)
            .map(|(&who, task)| {
                (
                    who,
                    task.works_repair,
                    w.unit(who).map(|u| (u.position.tile_floor(), u.task)),
                )
            })
            .collect();
        assert!(
            b.hp == b.max_hp,
            "{:?} at {} of {} parked {} crew {crew:?}",
            b.kind,
            b.hp,
            b.max_hp,
            w.construction_parked(id)
        );
    }
    assert!(w.player_economy(P0).unwrap().stockpile.stone < before);
}

#[test]
fn the_reserve_is_left_alone_and_nobody_stands_at_an_unpaid_repair() {
    let (mut w, _, _) = domain(10);
    let house = built(&mut w, BuildingKind::House, 100, 80);
    w.issue_manager_reserve(P0, Some(100)).unwrap();
    damage(&mut w, house);
    minutes(&mut w, 2);
    assert!(!whole(&w, house));
    assert_eq!(w.economy.builders.assigned_count(house), 0);
    w.issue_manager_reserve(P0, Some(0)).unwrap();
    minutes(&mut w, 3);
    assert!(whole(&w, house));
}

#[test]
fn a_repair_waits_while_an_enemy_stands_there() {
    let (mut w, _, _) = domain(10);
    let house = built(&mut w, BuildingKind::House, 140, 90);
    damage(&mut w, house);
    let at = WorldPosition::from_tile_center(TileCoord::new(143, 90)).unwrap();
    let enemy = w.spawn_kind(PlayerId(1), UnitKind::Militia, at).unwrap();
    minutes(&mut w, 1);
    assert!(!whole(&w, house));
    w.issue_delete(PlayerId(1), &[enemy]).unwrap();
    minutes(&mut w, 4);
    assert!(whole(&w, house));
}

#[test]
fn a_few_villagers_go_and_at_most_one_farmer_leaves_its_field() {
    let (mut w, _, _) = domain(0);
    let farmers: Vec<_> = (0..8)
        .map(|i| {
            let farm = built(
                &mut w,
                BuildingKind::Farm,
                96 + 3 * (i % 4),
                96 + 3 * (i / 4),
            );
            let tile = TileCoord::new(96 + i, 103);
            let at = WorldPosition::from_tile_center(tile).unwrap();
            let id = w.spawn_villager(P0, at).unwrap();
            w.issue_farm(P0, id, farm).unwrap();
            id
        })
        .collect();
    minutes(&mut w, 1);
    let castle = built(&mut w, BuildingKind::Castle, 112, 96);
    damage(&mut w, castle);
    let (mut most, mut off_fields) = (0, 0);
    for _ in 0..120 {
        advance(&mut w, 20);
        let jobs = farmers.iter().filter(|&&id| {
            let job = w.economy.builders.get(&id);
            job.is_some_and(|task| task.building == castle)
        });
        most = most.max(jobs.count());
        let fields = farmers.iter().filter(|&&id| {
            matches!(
                w.economy.dispatch.lent.get(&id),
                Some((_, WorkTarget::Farm(_)))
            )
        });
        off_fields = off_fields.max(fields.count());
    }
    // Three to a site at most, and one of them from a field.
    assert!((1..=3).contains(&most), "{most} on the castle");
    assert!(off_fields <= 1, "{off_fields} left their fields");
    minutes(&mut w, 30);
    let hp = w.building(castle).unwrap().hp;
    assert!(whole(&w, castle), "castle at {hp}");
}

#[test]
fn a_farmer_goes_back_to_its_field_when_the_money_runs_out() {
    let (mut w, _, _) = domain(0);
    let farm = built(&mut w, BuildingKind::Farm, 96, 96);
    let at = WorldPosition::from_tile_center(TileCoord::new(96, 103)).unwrap();
    let farmer = w.spawn_villager(P0, at).unwrap();
    w.issue_farm(P0, farmer, farm).unwrap();
    minutes(&mut w, 1);
    let castle = built(&mut w, BuildingKind::Castle, 112, 96);
    damage(&mut w, castle);
    for _ in 0..120 {
        advance(&mut w, 20);
        if w.economy.dispatch.lent.get(&farmer).is_some() {
            break;
        }
    }
    assert!(w.economy.dispatch.lent.get(&farmer).is_some());
    w.issue_manager_reserve(P0, Some(100)).unwrap();
    minutes(&mut w, 1);
    assert!(w.economy.builders.get(&farmer).is_none());
    assert!(w.unit(farmer).unwrap().task != crate::UnitTask::Idle);
}

#[test]
fn a_farmer_goes_back_to_its_field_when_the_repair_ends() {
    let (mut w, _, _) = domain(0);
    let farm = built(&mut w, BuildingKind::Farm, 96, 96);
    let at = WorldPosition::from_tile_center(TileCoord::new(96, 103)).unwrap();
    let farmer = w.spawn_villager(P0, at).unwrap();
    w.issue_farm(P0, farmer, farm).unwrap();
    minutes(&mut w, 1);
    let house = built(&mut w, BuildingKind::House, 112, 96);
    damage(&mut w, house);
    let mut was_lent = false;
    for _ in 0..20_000 {
        advance(&mut w, 1);
        was_lent |= w.economy.dispatch.lent.get(&farmer).is_some();
        if whole(&w, house) {
            break;
        }
    }
    assert!(was_lent && whole(&w, house));
    assert!(w.economy.builders.get(&farmer).is_none());
    let field = w.economy.gatherers.get(&farmer).and_then(|g| g.farm);
    assert_eq!(field, Some(farm));
}

/// Two villagers of one domain, the first walled in where it was born, and a
/// damaged castle. The second is kept busy when `other` is set, and is not
/// there at all otherwise. Says whether the castle was ever marked cut off.
fn cut_off_with_one_walled_in(other: bool) -> bool {
    let (mut w, town) = setup();
    for (x, y) in (96..=100).flat_map(|x| (96..=100).map(move |y| (x, y))) {
        if x == 96 || x == 100 || y == 96 || y == 100 {
            built(&mut w, BuildingKind::StoneWall, x, y);
        }
    }
    let spawn = |w: &mut GameWorld, x, y| {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
        w.spawn_villager(P0, at).unwrap()
    };
    spawn(&mut w, 98, 98);
    let free = other.then(|| spawn(&mut w, 86, 86));
    w.issue_train(P0, town, UnitKind::Steward).unwrap();
    let ticks = 60 * w.config().tick_hz + 20;
    advance(&mut w, ticks);
    let castle = built(&mut w, BuildingKind::Castle, 112, 96);
    damage(&mut w, castle);
    let mut marked = false;
    for _ in 0..10 * w.config().tick_hz {
        if let Some(id) = free {
            let index = w.lookup[&id];
            w.units[index].state.carried = Some(crate::CarriedResource {
                kind: aoe_map::ResourceKind::Wood,
                amount: 5,
            });
        }
        advance(&mut w, 1);
        marked |= w.construction_parked(castle);
    }
    marked
}

#[test]
fn a_repair_is_cut_off_only_when_nobody_of_the_domain_could_walk_there() {
    assert!(cut_off_with_one_walled_in(false));
    assert!(!cut_off_with_one_walled_in(true));
}
