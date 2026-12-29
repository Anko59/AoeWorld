//! Towns, raids, sieges and passages: found in a made-up game, cut out and played.
use super::*;

mod alarm;
mod battlefields;
mod draws;
mod expedition;
mod frontier;
mod relief;
use crate::game_score::fidelity::games;
use crate::game_score::fidelity::landing::beaches;
use crate::game_score::fidelity::moments::{Found, Moment};
use crate::game_score::fidelity::passage::narrowest;
use crate::game_score::fidelity::scene::{dead, ordered, villagers};
use crate::game_score::fidelity::whole::{self, Watch, agree};
use aoe_core::TileRect;
use aoe_simulation::{BuildingKind, StageBuilding};

/// A village on open ground with 16 villagers or so and its Steward, led by the computer.
fn village(directory: &Path) -> (GameWorld, [u8; 32], TileCoord) {
    let (mut world, hash) = map(directory);
    let at = field(&world);
    world.initialize_village(PlayerId(0), at).unwrap();
    for x in -6..6 {
        let tile = TileCoord::new(at.x + x, at.y + 9);
        world
            .spawn_kind(PlayerId(0), UnitKind::Villager, centre(tile))
            .unwrap();
    }
    world.set_diplomacy_ai_seats(&[PlayerId(0)]);
    let content = *blake3::Hash::from_hex(&hash).unwrap().as_bytes();
    (world, content, at)
}

/// Finished buildings of the village, all at once; gives back how many found room.
fn build(world: &mut GameWorld, kind: BuildingKind, at: impl Iterator<Item = TileRect>) -> usize {
    let mut list = world.stage_list();
    list.players.clear();
    list.units.clear();
    let player = PlayerId(0);
    list.buildings = at
        .map(|footprint| StageBuilding {
            player,
            kind,
            footprint,
        })
        .collect();
    world.apply_stage_list(&list).buildings_placed
}

/// A town of any size.
const ANY: Size = Size {
    about: 20,
    from: 1,
    to: 400,
};

#[test]
fn a_town_needs_a_steward_and_belongs_to_no_person() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, content, _) = village(dir.path());
    let town = Kind::Town(ANY);
    assert!(game(&world, content).moments(town, 5, 1).is_empty());
    world.seat_start_stewards();
    let mut game = game(&world, content);
    let found = game.moments(town, 5, 1);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].cast, Cast::Town(PlayerId(0), Vec::new()));
    // It has no Farm yet, and nobody raids it.
    assert!(game.moments(Kind::LateTown, 5, 1).is_empty());
    assert!(game.moments(Kind::Raid, 5, 1).is_empty());
    game.people = vec![PlayerId(0)];
    assert!(game.moments(town, 5, 1).is_empty());
}

/// Plays on until one of `men` has somebody to strike.
fn until_struck(world: &mut GameWorld, men: &[EntityId]) {
    let strikes = |world: &GameWorld| {
        let of = |id: &EntityId| world.unit(*id).is_some_and(|u| u.attack_target.is_some());
        men.iter().any(of)
    };
    for _ in 0..100 {
        if !strikes(world) {
            world.advance();
        }
    }
}

/// Every run of the scenario `id` on `found`, watched and unwatched.
fn both_ways(directory: &Path, id: &str, found: &Moment) -> [Run; 2] {
    let scenario = SCENARIOS.iter().position(|s| s.id == id).unwrap();
    [true, false].map(|watched| {
        let job = Job {
            scenario,
            moment: 0,
            nudge: 0,
            watched,
        };
        play::play(
            play::bare(directory, &found.map, found.cut).unwrap(),
            found,
            job,
        )
        .unwrap()
    })
}

/// A few enemies who strike in a town make it a raid, which is played both ways: who falls, and
/// how long an enemy stands in the town.
#[test]
fn a_raid_is_found_and_played_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, content, at) = village(dir.path());
    world.seat_start_stewards();
    let raider = PlayerId(1);
    let men = stand(&mut world, raider, TileCoord::new(at.x, at.y + 21), 6);
    until_struck(&mut world, &men);
    let game = game(&world, content);
    assert!(game.moments(Kind::Town(ANY), 5, 1).is_empty());
    let found = game.moments(Kind::Raid, 5, 1);
    assert_eq!(found.len(), 1);
    let Cast::Town(realm, raiders) = &found[0].cast else {
        panic!("{:?}", found[0].cast);
    };
    assert_eq!((*realm, raiders.len()), (PlayerId(0), men.len()));
    for run in both_ways(dir.path(), "e3", &found[0]) {
        for figure in SCENARIOS[run.scenario].figures {
            assert!(run.figures.contains_key(figure.id), "{}", figure.id);
        }
        assert!(run.figures["raided"] > 0.0, "{:?}", run.figures);
    }
}

/// Walls make a town a fortified one, and an army in it an attack on it: what falls is counted.
#[test]
fn an_attack_on_a_fortified_town_is_found_and_played_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, content, at) = village(dir.path());
    world.seat_start_stewards();
    let walls = (0..6).map(|n| TileRect::from_xywh(at.x - 3 + n, at.y - 12, 1, 1));
    assert_eq!(build(&mut world, BuildingKind::PalisadeWall, walls), 6);
    let enemy = PlayerId(1);
    let men = stand(&mut world, enemy, TileCoord::new(at.x, at.y + 21), 40);
    let mut found = Vec::new();
    for _ in 0..60 {
        for _ in 0..5 {
            world.advance();
        }
        found = game(&world, content).moments(Kind::Siege, 5, 1);
        if !found.is_empty() {
            break;
        }
    }
    let Some(Cast::Siege(realm, [attack, _])) = found.first().map(|found| &found.cast) else {
        let seen = game(&world, content).world;
        let alive: Vec<_> = seen.units.iter().filter(|u| u.unit.hp > 0).collect();
        let theirs: Vec<_> = alive.iter().filter(|u| u.unit.player == enemy).collect();
        let strike = theirs.iter().filter(|u| u.unit.attack_target.is_some());
        let stewards = alive.iter().filter(|u| u.unit.kind == UnitKind::Steward);
        let buildings: Vec<_> = seen.buildings.iter().map(|b| (b.kind, b.state)).collect();
        panic!(
            "no siege: {} enemies, {} of them strike, {} Stewards, {buildings:?}",
            theirs.len(),
            strike.count(),
            stewards.count()
        );
    };
    assert_eq!(*realm, PlayerId(0));
    assert!(attack.iter().all(|id| men.contains(id)));
    for run in both_ways(dir.path(), "b1", &found[0]) {
        let fell = ["killed", "razed", "lost_attackers"].map(|id| run.figures[id]);
        assert!(fell.iter().sum::<f64>() > 0.0, "{:?}", run.figures);
        for id in ["works", "taken"] {
            assert!(run.figures.contains_key(id), "{id}");
        }
    }
}

/// The world's list of units leaves out who is inside a building: he is not dead for that.
#[test]
fn a_villager_who_shelters_is_not_counted_as_killed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, _, _) = village(dir.path());
    let folk = villagers(&world, PlayerId(0));
    let center = world
        .buildings()
        .find(|b| b.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world.issue_garrison(PlayerId(0), folk[0], center).unwrap();
    for _ in 0..600 {
        if world.unit(folk[0]).is_some() {
            world.advance();
        }
    }
    assert!(world.unit(folk[0]).is_none());
    assert_eq!(dead(&world, &folk), 0);
    assert_eq!(villagers(&world, PlayerId(0)).len(), folk.len());
    assert_eq!(dead(&world, &[EntityId(u32::MAX)]), 1);
}

/// A place that does not fit keeps no ground from one that does and lies across it.
#[test]
fn a_place_that_does_not_fit_stands_in_nobodys_way() {
    let dir = tempfile::tempdir().unwrap();
    let (world, content, _) = village(dir.path());
    let game = game(&world, content);
    let found = [0, 10].map(|x| Found {
        place: TileRect::from_xywh(x, 0, 50, 50),
        cast: Cast::March(Vec::new()),
        off: f64::from(x),
    });
    let better = |fits: &dyn Fn(&Found) -> bool| {
        let taken = game.apart(&found, 5, 1, fits);
        taken.iter().map(|found| found.off).collect::<Vec<_>>()
    };
    assert_eq!(better(&|_| true), [0.0]);
    assert_eq!(better(&|found| found.off > 0.0), [10.0]);
}

/// A wall across the place with a gap of four tiles; a second gap decides when it is wider.
#[test]
fn the_widest_way_says_how_narrow_a_passage_is() {
    let place = TileRect::from_xywh(1_000, 500, 120, 60);
    let (from, to) = (TileCoord::new(1_015, 530), TileCoord::new(1_105, 530));
    let width = |gaps: &'static [(i32, i32)]| {
        let open = move |y: i32| gaps.iter().any(|&(top, end)| (top..end).contains(&y));
        narrowest(place, from, to, move |tile| {
            // Half tiles to the nearest solid tile, as `GameWorld::static_clearance` has it.
            (0..8)
                .find(|&far| {
                    (tile.x - far..=tile.x + far).contains(&1_060)
                        && (tile.y - far..=tile.y + far).any(|y| !open(y))
                })
                .map_or(15, |far| (2 * far).try_into().unwrap())
        })
    };
    let one = width(&[(528, 532)]).unwrap();
    let two = width(&[(528, 532), (505, 517)]).unwrap();
    assert!(one <= 5, "{one}");
    assert!(two > 5, "{two}");
    assert_eq!(width(&[]), None);
}

#[test]
fn arrivals_are_judged_by_the_order_the_men_stood_in() {
    assert_eq!(ordered(&[(10.0, 5), (20.0, 9), (30.0, 12)]), Some(100.0));
    assert_eq!(ordered(&[(10.0, 12), (20.0, 9), (30.0, 5)]), Some(0.0));
    // Side by side, or in the same second: neither was first.
    assert_eq!(ordered(&[(10.0, 5), (10.5, 9), (30.0, 5)]), Some(0.0));
    assert_eq!(ordered(&[(10.0, 5)]), None);
}

#[test]
fn two_games_are_alike_when_the_same_realms_are_the_larger_ones() {
    let people = |of: &[(u16, u64)]| -> std::collections::BTreeMap<_, _> {
        of.iter().map(|&(p, n)| (PlayerId(p), n)).collect()
    };
    let one = people(&[(0, 50), (1, 30), (2, 10)]);
    assert_eq!(agree(&one, &people(&[(0, 9), (1, 8), (2, 7)])), Some(100.0));
    assert_eq!(agree(&one, &people(&[(0, 1), (1, 2), (2, 3)])), Some(0.0));
    // A realm that is gone has nobody.
    let gone = agree(&one, &people(&[(0, 5), (2, 6)])).unwrap();
    assert!((gone - 100.0 / 3.0).abs() < 1e-9, "{gone}");
    assert_eq!(agree(&people(&[(0, 5)]), &people(&[(0, 6)])), None);
}

/// What is brought home agrees with the world's own books to the last unit, and who dies before
/// the first look is counted.
#[test]
fn a_whole_game_misses_no_delivery_and_no_death() {
    // Open ground, where everybody can walk: a village that lives on Farms.
    let (mut world, at) = (plain(), TileCoord::new(216, 216));
    world.set_tick_hz(aoe_server::Config::DEFAULT_SIM_HZ);
    world.initialize_village(PlayerId(0), at).unwrap();
    // The village's own soldiers stand around one enemy: nobody hunts its villagers.
    let near = TileCoord::new(at.x, at.y + 21);
    stand(&mut world, PlayerId(1), near, 1);
    let guards = TileCoord::new(near.x, near.y + 1);
    stand(&mut world, PlayerId(0), guards, 40);
    // One on each side of the Town Center, for the first villager who can walk there.
    let center = world
        .buildings()
        .find(|b| b.kind == BuildingKind::TownCenter)
        .map(|b| b.footprint)
        .unwrap();
    let (from, to) = (center.min, center.max);
    let side = BuildingKind::Farm.rules().side;
    let corners = [
        (from.x - side - 1, from.y),
        (to.x + 1, from.y),
        (from.x, from.y - side - 1),
        (from.x, to.y + 1),
    ];
    let fields = corners.map(|(x, y)| TileRect::from_xywh(x, y, side, side));
    let laid = build(&mut world, BuildingKind::Farm, fields.into_iter());
    let farms = world.buildings().filter(|b| b.kind == BuildingKind::Farm);
    let farms: Vec<_> = farms.map(|b| b.id).collect();
    let mut folk = villagers(&world, PlayerId(0));
    let mut refused = Vec::new();
    let mut farmers = 0;
    for farm in farms {
        let goes = folk.iter().position(|&man| {
            let order = world.issue_farm(PlayerId(0), man, farm);
            refused.extend(order.as_ref().err().map(|error| format!("{error:?}")));
            order.is_ok()
        });
        if let Some(n) = goes {
            folk.remove(n);
            farmers += 1;
        }
    }
    assert!(farmers > 0, "{laid} Farms, orders refused: {refused:?}");
    world.start_match_statistics(None);
    let mut watch = Watch::new(&world);
    while !(world.tick().0 + 1).is_multiple_of(5 * games::MINUTE) {
        world.advance();
        watch.book(&world);
    }
    watch.look(&world);
    let mut brought = [0; 4];
    for realm in world.take_match_statistics().realms {
        for (sum, more) in brought.iter_mut().zip(realm.deliveries) {
            *sum += more;
        }
    }
    let food = brought.iter().sum::<u64>();
    let folk = world.units().filter(|u| u.kind == UnitKind::Villager);
    let folk: Vec<_> = folk.map(|u| (u.position, u.task, u.carried)).collect();
    assert!(food > 0, "{farmers} farmers brought nothing home: {folk:?}");
    assert_eq!(watch.brought, brought);
    let figures = watch.figures();
    assert_eq!(figures["held"], 100.0);
    let stock = world.player_economy(PlayerId(0)).unwrap().stockpile;
    assert_eq!(figures["hungry"], if stock.food == 0 { 100.0 } else { 0.0 });
    assert_eq!(
        figures["stored_food"],
        world
            .players()
            .filter(|p| p.player == PlayerId(0) || p.player == PlayerId(1))
            .map(|p| f64::from(p.stockpile.food))
            .sum::<f64>()
    );
    let lost = watch.figures()["lost"];
    assert!(lost >= 1.0, "{lost}");
}

/// Two villages of computer players, a minute of the game each way.
#[test]
fn a_whole_game_is_played_both_ways_from_a_stage_list() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, content, at) = village(dir.path());
    let around = [(40, 0), (-40, 0), (0, 40), (0, -40), (60, 60), (-60, -60)];
    let settles = around.iter().any(|&(x, y)| {
        let there = TileCoord::new(at.x + x, at.y + y);
        world.initialize_village(PlayerId(1), there).is_ok()
    });
    assert!(settles, "no room for a second village");
    let hash = blake3::Hash::from_bytes(content).to_hex().to_string();
    let stage = serde_json::json!({
        "place": "nowhere", "package_hash": hash, "commit": "0", "stage": "early", "tick": 600,
        "list": world.stage_list(),
    });
    // Not among the maps, where every file is read as one.
    let lists = tempfile::tempdir().unwrap();
    let path = lists.path().join("early.json");
    std::fs::write(&path, stage.to_string()).unwrap();
    let (runs, told) = {
        let saved = std::cell::RefCell::new(Vec::new());
        let save = |runs: &[Run], _: &[String]| {
            saved.borrow_mut().push(runs.len());
            Ok(())
        };
        let played = whole::play_all(&[path], dir.path(), 1, 2, 1, save).unwrap();
        assert_eq!(saved.into_inner(), [2, 4]);
        played
    };
    assert_eq!((runs.len(), told.len()), (4, 1));
    for run in &runs {
        for figure in SCENARIOS[run.scenario].figures {
            let there = figure.id != "order" || run.nudge == 0;
            assert_eq!(run.figures.contains_key(figure.id), there, "{}", figure.id);
        }
        assert_eq!(run.figures["realms"], 2.0);
    }
    // How alike the games are is told, but not whether it is more than chance.
    let order = SCENARIOS[runs[0].scenario].figures;
    let order = order.iter().find(|figure| figure.id == "order").unwrap();
    let order = compare(order, &[(&runs[0], &runs[1]), (&runs[2], &runs[3])]).unwrap();
    assert!(order.watched.spread.is_none() && order.real.is_none());
}

#[test]
fn a_ship_lands_at_the_water_nearest_the_goal() {
    let tile = TileCoord::new;
    // Water west of x = 10, and a pond at the goal that no ship reaches.
    let water = |at: TileCoord| Some(at.x < 10 || at == tile(20, 4));
    let found = beaches(tile(0, 0), tile(20, 5), water);
    assert_eq!(found[0], tile(10, 5));
    assert!(found.iter().all(|at| at.x == 10));
    assert!(beaches(tile(0, 0), tile(20, 5), |_| Some(true)).is_empty());
}

/// No ship floats in the made-up game, so its save is told that a soldier is one.
#[test]
fn soldiers_aboard_near_a_defended_shore_are_a_landing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut world, content, at) = village(dir.path());
    let men = stand(&mut world, PlayerId(1), TileCoord::new(at.x + 20, at.y), 7);
    let mut game = game(&world, content);
    let (ship, party) = (men[0], &men[1..]);
    assert!(game.moments(Kind::Landing, 5, 1).is_empty());
    for man in &mut game.world.units {
        if man.unit.id == ship {
            man.unit.kind = UnitKind::TransportShip;
        } else if party.contains(&man.unit.id) {
            man.embarked_in = Some(ship);
        }
    }
    for man in &mut game.world.units {
        if man.unit.player == PlayerId(0) && man.unit.kind == UnitKind::Villager {
            man.unit.kind = UnitKind::ManAtArms;
        }
    }
    let found = game.moments(Kind::Landing, 5, 1);
    assert_eq!(found.len(), 1);
    let Cast::Landing(realm, _, ships, [land, defend]) = &found[0].cast else {
        panic!("a landing");
    };
    assert_eq!(*realm, PlayerId(0));
    assert_eq!(ships[..], [ship]);
    assert_eq!(land, party);
    assert!(defend.len() >= 12);
    // The men aboard come with their ship.
    let aboard = found[0].start.units.iter();
    assert_eq!(aboard.filter(|u| u.embarked_in == Some(ship)).count(), 6);
}

#[test]
fn mixed_lines_need_siege_and_an_enemy_tower_and_play_the_same_start() {
    let mut world = plain();
    let at = TileCoord::new(192, 192);
    let kind = BuildingKind::WatchTower;
    let rules = kind.rules();
    let tower = TileRect::from_xywh(at.x, at.y, rules.side, rules.depth);
    assert_eq!(build(&mut world, kind, std::iter::once(tower)), 1);
    stand(&mut world, PlayerId(0), TileCoord::new(178, 205), 30);
    stand(&mut world, PlayerId(1), TileCoord::new(206, 205), 30);
    assert!(game(&world, NO_MAP).mixed().is_empty());
    world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Onager,
            centre(TileCoord::new(216, 201)),
        )
        .unwrap();
    // A cut should also release the buffer of the rest of the world.
    stand(&mut world, PlayerId(1), TileCoord::new(80, 80), 260);
    let mut source = game(&world, NO_MAP);
    let moments = source.moments(Kind::Mixed, 2, 1);
    assert_eq!(moments.len(), 1);
    let moment = &moments[0];
    assert!(moment.start.units.capacity() < source.world.units.len());
    source.people.push(PlayerId(1));
    assert!(source.moments(Kind::Mixed, 2, 1).is_empty());
    let scenario = SCENARIOS.iter().position(|s| s.id == "f3").unwrap();
    for watched in [true, false] {
        let job = Job {
            scenario,
            moment: 0,
            nudge: 1,
            watched,
        };
        let run = play::play(plain(), moment, job).unwrap();
        assert_eq!(run.units, 65);
        assert!(run.figures["recovered"] > 0.0);
        assert!(run.figures["holds_large"] + run.figures["holds_small"] <= 1.0);
        for id in [
            "towers",
            "goods_large",
            "goods_small",
            "lost_large_siege",
            "lost_small",
            "won_large",
        ] {
            assert!(run.figures.contains_key(id), "{id}");
        }
    }
}
