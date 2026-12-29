//! `fidelity --record`: every fight of one night played watched and unwatched, each written out
//! whole: the start, what changed second by second, and how it ended. Fights of a third of the
//! ground go to `kept`, the rest to `open`.
use super::super::super::BoxError;
use super::super::moments::{Cast, Moment, is_soldier};
use super::super::play::{self, cpu};
use super::super::scenarios::CLASSES;
use super::super::scene::everybody;
use super::super::{Options, draw};
use super::find::{self, Fight};
use super::outcome::{Outcome, Play, STEP, Side, winner};
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_simulation::{BuildingKind, GameUnit, GameWorld, Terrain, UnitKind, army_class};
use serde_json::{Value, json};
use std::{borrow::Cow, collections::BTreeMap, fs, io::Write, path::Path, sync::Mutex};

/// A fight is looked at for so long at most, and ends so long after the last loss.
const SECONDS: u64 = 10 * 60;
const CALM: u64 = 2 * 60;
/// A fight in which watched plays lose fewer units than this says nothing.
const LOSSES: f64 = 10.0;
const WATCHED: u64 = 4;
const UNWATCHED: u64 = 2;

/// Which side each unit and finished building belongs to at the start.
struct Roster {
    men: BTreeMap<EntityId, (usize, PlayerId, &'static str)>,
    buildings: BTreeMap<EntityId, (usize, BuildingKind)>,
}

fn arm(kind: UnitKind) -> &'static str {
    match (kind, army_class(kind)) {
        (UnitKind::Villager, _) => "villagers",
        (_, Some(class)) => CLASSES[class],
        _ => "others",
    }
}

/// Whose the armies of a battle are, in their order; empty for an attack on a town.
fn owners(moment: &Moment) -> Vec<Option<PlayerId>> {
    let Cast::Battle(armies) = &moment.cast else {
        return Vec::new();
    };
    let owner = |id: EntityId| {
        let mut units = moment.start.units.iter();
        units.find(|u| u.unit.id == id).map(|u| u.unit.player)
    };
    armies
        .iter()
        .map(|army| army.first().and_then(|m| owner(m.0)))
        .collect()
}

/// The side of a player's unit of `kind` in this fight, if it takes part.
fn side(
    moment: &Moment,
    owners: &[Option<PlayerId>],
    player: PlayerId,
    kind: UnitKind,
) -> Option<usize> {
    let fighter = is_soldier(kind) || kind == UnitKind::Monk;
    match &moment.cast {
        Cast::Battle(_) => owners
            .iter()
            .position(|owner| *owner == Some(player))
            .filter(|_| fighter),
        Cast::Siege(realm, _) if player == *realm => {
            (fighter || kind == UnitKind::Villager).then_some(1)
        }
        Cast::Siege(realm, _) => (fighter && moment.start.at_war(player, *realm)).then_some(0),
        _ => None,
    }
}

impl Roster {
    fn new(world: &GameWorld, moment: &Moment) -> Self {
        let armies = owners(moment);
        let men = everybody(world)
            .into_iter()
            .filter_map(|u| {
                let side = side(moment, &armies, u.player, u.kind)?;
                Some((u.id, (side, u.player, arm(u.kind))))
            })
            .collect::<BTreeMap<_, _>>();
        let owners: BTreeMap<PlayerId, usize> = men
            .values()
            .map(|&(side, player, _)| (player, side))
            .collect();
        let buildings = world
            .buildings()
            .filter(|b| b.is_complete() && b.kind != BuildingKind::Farm)
            .filter_map(|b| Some((b.id, (*owners.get(&b.player)?, b.kind))))
            .collect();
        Self { men, buildings }
    }

    fn count(&self) -> [usize; 2] {
        let mut count = [0; 2];
        for &(side, ..) in self.men.values() {
            count[side] += 1;
        }
        count
    }
}

/// The living units of the roster, by id. One a Monk has turned is lost to its side.
fn living(world: &GameWorld, roster: &Roster) -> BTreeMap<EntityId, GameUnit> {
    everybody(world)
        .into_iter()
        .filter(|u| roster.men.get(&u.id).is_some_and(|m| m.1 == u.player))
        .map(|u| (u.id, u))
        .collect()
}

fn middle(place: TileRect) -> TileRect {
    let (w, h) = (place.width() / 4, place.height() / 4);
    TileRect::from_xywh(place.min.x + w, place.min.y + h, 2 * w, 2 * h)
}

struct Played {
    play: Play,
    /// One line a second of what changed.
    records: Vec<u8>,
}

fn run(
    mut world: GameWorld,
    moment: &Moment,
    nudge: u64,
    watched: bool,
) -> Result<Played, BoxError> {
    let start = moment.nudged(nudge);
    world.set_human_seats(&[play::onlooker(&start)]);
    let views = play::views(&world, watched);
    world.set_human_views(&views);
    play::lay(&mut world, &moment.map, Cow::Owned(start))?;
    let roster = Roster::new(&world, moment);
    let men = roster.count();
    let hz = u64::from(world.config().tick_hz);
    let mut told = BTreeMap::<EntityId, (i32, i32, u16)>::new();
    let mut walls = BTreeMap::<EntityId, u16>::new();
    let mut records = Vec::new();
    let mut sides: [Side; 2] = Default::default();
    let (mut alive, mut standing) = (roster.men.len(), roster.buildings.len());
    let (mut last, mut cpu_ns, mut unit_ticks, mut second) = (0, 0, 0, 0u64);
    loop {
        let units = world.units().count() as u64;
        let from = cpu()?;
        for _ in 0..hz {
            world.set_human_views(&views);
            world.advance();
        }
        cpu_ns += cpu()? - from;
        unit_ticks += units * hz;
        second += 1;
        let now = living(&world, &roster);
        let mut changed = Vec::new();
        for &id in roster.men.keys() {
            let state = now.get(&id).map_or((0, 0, 0), |u| {
                let at = u.position.tile_floor();
                (at.x - moment.place.min.x, at.y - moment.place.min.y, u.hp)
            });
            let before = told.insert(id, state);
            if before != Some(state) && (state.2 > 0 || before.is_some()) {
                changed.push(json!([id.0, state.0, state.1, state.2]));
            }
        }
        let mut fallen = Vec::new();
        let mut stand = 0;
        for &id in roster.buildings.keys() {
            let hp = world.building(id).map_or(0, |b| b.hp);
            stand += usize::from(hp > 0);
            if walls.insert(id, hp) != Some(hp) {
                fallen.push(json!([id.0, hp]));
            }
        }
        serde_json::to_writer(
            &mut records,
            &json!({"t": second, "u": changed, "b": fallen}),
        )?;
        records.write_all(b"\n")?;
        if now.len() < alive || stand < standing {
            last = second;
            (alive, standing) = (now.len(), stand);
        }
        let mut left = [0; 2];
        for id in now.keys() {
            left[roster.men[id].0] += 1;
        }
        let over = left.contains(&0) || second >= SECONDS.min(last + CALM);
        if second.is_multiple_of(STEP) || over {
            for (n, side) in sides.iter_mut().enumerate() {
                side.curve.push((men[n] - left[n]) as f64);
            }
        }
        if !over {
            continue;
        }
        let ground = middle(moment.place);
        for (id, &(n, _, arm)) in &roster.men {
            match now.get(id) {
                None => *sides[n].lost.entry(arm.to_owned()).or_default() += 1.0,
                Some(u) if ground.contains(u.position.tile_floor()) => sides[n].holds += 1.0,
                Some(_) => {}
            }
        }
        for (&id, &(n, kind)) in &roster.buildings {
            if world.building(id).is_none() {
                let name = format!("{kind:?}");
                *sides[n].buildings_lost.entry(name).or_default() += 1.0;
            }
        }
        let outcome = Outcome {
            sides,
            seconds: last as f64,
            winner: winner(left, men),
        };
        let play = Play {
            outcome,
            cpu_ns,
            unit_ticks,
        };
        return Ok(Played { play, records });
    }
}

/// Everything a model may know of a fight at its start.
fn start(mut world: GameWorld, fight: Fight, id: &str, moment: &Moment) -> Result<Value, BoxError> {
    play::lay(&mut world, &moment.map, Cow::Borrowed(&moment.start))?;
    let roster = Roster::new(&world, moment);
    let (place, corner) = (moment.place, moment.place.min);
    let tile = |n: i32| f64::from(n) / f64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
    let units: Vec<Value> = everybody(&world)
        .into_iter()
        .map(|u| {
            let stats = world.unit_state_stats(&u);
            json!({
                "id": u.id.0, "player": u.player.0,
                "side": roster.men.get(&u.id).map(|m| m.0),
                "kind": format!("{:?}", u.kind), "arm": arm(u.kind),
                "x": tile(u.position.x) - f64::from(corner.x),
                "y": tile(u.position.y) - f64::from(corner.y),
                "hp": u.hp, "max_hp": u.max_hp,
                "target": u.attack_target.map(|t| t.0), "moving": u.moving,
                "stance": format!("{:?}", u.stance),
                "attack": stats.attack,
                "damage": format!("{:?}", stats.attack_kind),
                "melee_armour": stats.melee_armour,
                "pierce_armour": stats.pierce_armour,
                "period_centiseconds": stats.attack_period_centiseconds,
                "speed_hundredths": stats.speed_hundredths,
                "range": stats.range, "min_range": stats.min_range,
            })
        })
        .collect();
    let buildings: Vec<Value> = world
        .buildings()
        .map(|b| {
            let ground = b.footprint;
            json!({
                "id": b.id.0, "player": b.player.0,
                "side": roster.buildings.get(&b.id).map(|m| m.0),
                "kind": format!("{:?}", b.kind),
                "x": ground.min.x - corner.x, "y": ground.min.y - corner.y,
                "w": ground.width(), "h": ground.height(),
                "hp": b.hp, "max_hp": b.max_hp, "complete": b.is_complete(),
                "garrison": b.garrison.iter().map(|g| g.unit.id.0).collect::<Vec<_>>(),
            })
        })
        .collect();
    let heights: Vec<Vec<Option<i16>>> = match world.terrain() {
        Terrain::Map { generator, .. } => (place.min.y..place.max.y)
            .map(|y| {
                (place.min.x..place.max.x)
                    .map(|x| {
                        let at = aoe_core::TileCoord::new(x, y);
                        let cell = generator.walk_at_with_cancel(at, &|| false).ok().flatten();
                        cell.map(|c| c.game_height_level)
                    })
                    .collect()
            })
            .collect(),
        Terrain::Uniform(_) => Vec::new(),
    };
    Ok(json!({
        "id": id, "kind": fight.name(),
        "width": place.width(), "height": place.height(),
        "seconds_at_most": SECONDS, "seconds_of_calm": CALM,
        "men": roster.count(), "buildings": roster.buildings.len(),
        "units": units, "structures": buildings,
        // Row by row from the corner; none where nobody walks.
        "heights": heights,
    }))
}

/// Tiles of a side of the squares of ground that are kept or open as a whole.
const GROUND: i32 = 768;

/// Whether the ground of a fight is kept from the authors of models. `None` where it lies on
/// both kinds: such a fight would show them a part of what is kept.
pub(super) fn kept(place: TileRect) -> Option<bool> {
    let squares = |from: i32, to: i32| from.div_euclid(GROUND)..=(to - 1).div_euclid(GROUND);
    let mut kinds = squares(place.min.x, place.max.x).flat_map(|x| {
        squares(place.min.y, place.max.y).map(move |y| {
            let hash = blake3::hash(format!("{x} {y}").as_bytes());
            hash.as_bytes()[0].is_multiple_of(3)
        })
    });
    let first = kinds.next()?;
    kinds.all(|kind| kind == first).then_some(first)
}

fn write(
    out: &Path,
    fight: Fight,
    moment: &Moment,
    packages: &Path,
) -> Result<Option<String>, BoxError> {
    let Some(kept) = kept(moment.place) else {
        return Ok(None);
    };
    let at = moment.place.min;
    let id = format!("{}-{}-{}-{}", fight.name(), moment.minute, at.x, at.y);
    let bare = || play::bare(packages, &moment.map, moment.cut);
    let mut played = Vec::new();
    for (mode, watched, count) in [("watched", true, WATCHED), ("unwatched", false, UNWATCHED)] {
        for nudge in 0..count {
            let done = run(bare()?, moment, nudge, watched)?;
            played.push((mode, nudge, done));
        }
    }
    let fallen: f64 = played
        .iter()
        .filter(|(mode, ..)| *mode == "watched")
        .flat_map(|(.., done)| done.play.outcome.sides.iter())
        .flat_map(|side| side.lost.values())
        .sum();
    if fallen / (WATCHED as f64) < LOSSES {
        return Ok(None);
    }
    let folder = out.join(if kept { "kept" } else { "open" }).join(&id);
    fs::create_dir_all(&folder)?;
    let told = start(bare()?, fight, &id, moment)?;
    fs::write(folder.join("start.json"), serde_json::to_vec(&told)?)?;
    for (mode, nudge, done) in played {
        let name = format!("{mode}-{nudge}");
        fs::write(folder.join(format!("{name}.jsonl")), done.records)?;
        let play = serde_json::to_vec(&done.play)?;
        fs::write(folder.join(format!("{name}.json")), play)?;
    }
    Ok(Some(id))
}

/// Records up to `--moments` fights of each kind of the night into `out`.
pub(in super::super) fn record(
    options: &Options,
    night: &Path,
    packages: &Path,
    out: &Path,
) -> Result<(), BoxError> {
    draw::prepare_map(night, packages)?;
    let mut snapshots = Vec::new();
    draw::each_snapshot(night, |game| {
        let found = find::of(&game, options.seed);
        println!("{}: {} fights", game.name, found.len());
        snapshots.push(found);
        Ok(())
    })?;
    let fights = find::in_turn(snapshots, options.moments)?;
    let waiting = Mutex::new(fights.iter());
    // Errors are told as text: they cross threads.
    let work = || -> Result<(), String> {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
        let pool = pool.map_err(|error| error.to_string())?;
        loop {
            let next = waiting.lock().map_err(|_| "a run panicked")?.next();
            let Some((fight, moment)) = next else {
                return Ok(());
            };
            let done = pool.install(|| {
                write(out, *fight, moment, packages).map_err(|error| error.to_string())
            })?;
            match done {
                Some(id) => println!("recorded {id}: {}", moment.told()),
                None => println!(
                    "left out, quiet or on the border of the kept ground: {}",
                    moment.told()
                ),
            }
        }
    };
    let ended: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..options.jobs.max(1))
            .map(|_| scope.spawn(work))
            .collect();
        let join = |t: std::thread::ScopedJoinHandle<'_, Result<(), String>>| {
            t.join()
                .unwrap_or_else(|_| Err("a run panicked".to_owned()))
        };
        threads.into_iter().map(join).collect()
    });
    for end in ended {
        end?;
    }
    Ok(())
}
