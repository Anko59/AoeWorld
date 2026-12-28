use crate::{Age, BuildingKind as B, GameWorld, Stockpile, UnitKind as U};
use aoe_core::{
    AlertKind, EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition,
};

const US: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn run(w: &mut GameWorld, seconds: u32) {
    for _ in 0..seconds * w.config().tick_hz {
        w.advance();
    }
}

fn realm() -> (GameWorld, EntityId, EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(144, 144, Seed(3085)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    for (p, x) in [(US, 14), (THEM, 102)] {
        w.insert_building(p, B::TownCenter, TileRect::from_xywh(x, 60, 4, 4), true)
            .unwrap();
    }
    let castle = w
        .insert_building(US, B::Castle, TileRect::from_xywh(30, 60, 4, 4), true)
        .unwrap();
    let ranger = w.spawn_kind(US, U::Ranger, at(24, 62)).unwrap();
    w.complete_research(US, crate::Tech::FeudalAge, &mut Vec::new());
    w.complete_research(US, crate::Tech::CastleAge, &mut Vec::new());
    let player = w.economy.players.get_mut(&US).unwrap();
    assert_eq!(player.age, Age::Castle);
    player.stockpile = Stockpile {
        food: 500,
        gold: 400,
        wood: 500,
        stone: 0,
    };
    (w, ranger, castle)
}

fn reload(w: &GameWorld) -> GameWorld {
    let save = w.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(w.config()).unwrap();
    restored
        .restore_snapshot(&save, [0; 32], &|| false)
        .unwrap();
    restored
}

#[test]
fn the_castle_takes_payment_for_two_spies_and_only_replaces_losses_after_a_pause() {
    let (mut w, ranger, castle) = realm();
    w.economy.players.get_mut(&US).unwrap().stockpile.gold = 39;
    run(&mut w, 5);
    assert!(w.building(castle).unwrap().production_queue.is_empty());
    assert_eq!(w.player_economy(US).unwrap().stockpile.food, 500);
    w.economy.players.get_mut(&US).unwrap().stockpile.gold = 400;
    run(&mut w, 3);
    assert_eq!(w.player_economy(US).unwrap().stockpile.gold, 360);
    let mut w = reload(&w);
    run(&mut w, 50);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 2);
    assert_eq!(w.player_economy(US).unwrap().stockpile.gold, 320);
    let mut w = reload(&w);
    let agents: Vec<_> = w
        .units()
        .filter(|u| u.kind == U::Spy)
        .map(|u| u.id)
        .collect();
    assert_eq!(agents.len(), 2);
    assert!(agents.iter().all(|&id| w.ranger_of(id) == Some(ranger)));
    w.issue_delete(US, &[agents[0]]).unwrap();
    run(&mut w, 20);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 1);
    assert!(w.building(castle).unwrap().production_queue.is_empty());
    run(&mut w, 38);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 2);
    w.release_ranger_scouts(US, &agents[1..]);
    w.issue_move(agents[1], at(35, 90)).unwrap();
    let mut w = reload(&w);
    run(&mut w, 30);
    assert_eq!(w.ranger_of(agents[1]), None);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 2);
}

#[test]
fn spies_watch_a_town_and_castle_from_outside_detection_and_report_a_departure_once() {
    let (mut w, ranger, _) = realm();
    w.insert_building(THEM, B::Castle, TileRect::from_xywh(92, 94, 4, 4), true)
        .unwrap();
    w.insert_building(
        THEM,
        B::WatchTower,
        TileRect::from_xywh(104, 45, 1, 1),
        true,
    )
    .unwrap();
    run(&mut w, 160);
    let report = w.ranger_status(ranger).unwrap();
    let posts = report.watches.map(|post| post.unwrap().1);
    assert_eq!(posts, [TileCoord::new(104, 62), TileCoord::new(94, 96)]);
    assert_eq!(w.spies_revealed(), 0);
    assert!(w.economy.rangers.spy_posts > 0);
    let agent = w
        .economy
        .rangers
        .records
        .get(&ranger)
        .unwrap()
        .patrol
        .agents[0]
        .unwrap();
    let origin = w.unit(agent.id).unwrap().position.tile_floor();
    assert!(super::distance(origin, posts[0]) < 20);
    for n in -1..=1 {
        let soldier = w
            .spawn_militia(THEM, at(origin.x + 2, origin.y + n))
            .unwrap();
        w.issue_move(soldier, at(40, origin.y + n)).unwrap();
    }
    run(&mut w, 4);
    assert!(w.ranger_status(ranger).unwrap().watches[0].unwrap().2 >= 3);
    run(&mut w, 10);
    let reports = w
        .hierarchy_alerts(US)
        .unwrap()
        .iter()
        .filter(|a| a.kind == AlertKind::ArmyApproaching)
        .count();
    assert_eq!(reports, 1);
}

#[test]
fn spies_never_take_a_players_recruit_or_an_unseen_objective() {
    let (mut w, ranger, castle) = realm();
    w.set_fog_disabled(false);
    w.issue_train(US, castle, U::Spy).unwrap();
    run(&mut w, 25);
    let own = w.units().find(|u| u.kind == U::Spy).unwrap().id;
    run(&mut w, 55);
    assert_eq!(w.ranger_of(own), None);
    let card = w.ranger_status(ranger).unwrap();
    assert_eq!(card.spies, 2);
    assert_eq!(card.watches, [None; 2]);
}

#[test]
fn conversion_frees_the_post_and_preserves_the_hiring_delay_across_a_save() {
    let (mut w, ranger, castle) = realm();
    run(&mut w, 55);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 2);
    let agent = w.units().find(|u| u.kind == U::Spy).unwrap().id;
    let mut changed = Vec::new();
    assert!(w.convert_unit(agent, THEM, &mut changed));
    assert_eq!(w.ranger_of(agent), None);
    assert_eq!(w.ranger_of(changed[0]), None);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 1);
    let mut w = reload(&w);
    run(&mut w, 25);
    assert!(w.building(castle).unwrap().production_queue.is_empty());
    run(&mut w, 35);
    assert_eq!(w.ranger_status(ranger).unwrap().spies, 2);
    assert_eq!(w.player_economy(US).unwrap().stockpile.gold, 280);
}

#[test]
fn spy_orders_replay_at_different_worker_counts() {
    let play = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _, _) = realm();
                run(&mut w, 85);
                w.canonical_hash()
            })
    };
    assert_eq!(play(1), play(4));
}
