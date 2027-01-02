//! Three moments of each scene for its pictures on the page (docs/scale/captains.md): the start, the
//! way there and the decision, as today's mind plays it. Each is an ordinary save in a folder of
//! its own, which `browser/night/game/scenes.mjs` opens and looks at.
use super::{
    BoxError, League, Who,
    ground::{self, Field},
    scene::{self, Goal, Scene},
    site,
    trial::{self, Army},
};
use crate::fingerprint;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, Seed, TileCoord, TileRect, WorldPosition};
use aoe_server::{HeadlessMatch, HeadlessPlan, civilisations::Civilisations};
use aoe_simulation::GameWorld;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Raise it when the same scene should get new pictures.
const VERSION: &str = "1";
const NAMES: [&str; 3] = ["start", "way", "decision"];
/// Seconds on each side of a moment in which men fall because of it.
const AROUND: usize = 3;

/// What each kind of scene asks, as a name that changes with it.
fn asked(league: League) -> Result<BTreeMap<String, String>, BoxError> {
    let scenes: Vec<Value> = serde_json::from_str(scene::source(league))?;
    let named = scenes.iter().filter_map(|scene| {
        let text = scene.to_string();
        let print = fingerprint::of([VERSION.as_bytes(), text.as_bytes()]);
        Some((scene["kind"].as_str()?.to_owned(), print))
    });
    Ok(named.collect())
}

/// What one second says about the moment that decides.
#[derive(Default)]
struct Second {
    /// The price of everybody lost until then.
    lost: f64,
    /// Every town of the scene, in the order of its armies.
    towns: Vec<Town>,
}

#[derive(Clone, Copy, Default)]
struct Town {
    /// Somebody else has it, or it is gone.
    taken: bool,
    gone: bool,
    /// Soldiers who fight beside it.
    fighting: usize,
}

/// Tiles from a town in which a fight is one for the town.
const BESIDE: i32 = 12;
/// Seconds without a fight that part two fights for a town.
const PAUSE: usize = 20;

fn middle(rect: &TileRect) -> TileCoord {
    TileCoord::new((rect.min.x + rect.max.x) / 2, (rect.min.y + rect.max.y) / 2)
}

fn second(w: &GameWorld, armies: &[Army]) -> Second {
    let fights: Vec<_> = armies
        .iter()
        .flat_map(Army::soldiers)
        .filter_map(|id| w.unit(id))
        .filter(|u| u.hp > 0 && u.attack_target.is_some())
        .map(|u| u.position.tile_floor())
        .collect();
    let town = |army: &Army, id, rect: &TileRect| {
        let owner = w.building(id).filter(|b| b.hp > 0).map(|b| b.player);
        let at = middle(rect);
        let beside = |to: &&TileCoord| (to.x - at.x).abs().max((to.y - at.y).abs()) <= BESIDE;
        Town {
            taken: owner != Some(army.player),
            gone: owner.is_none(),
            fighting: fights.iter().filter(beside).count(),
        }
    };
    let towns = armies
        .iter()
        .flat_map(|a| a.towns.iter().map(move |t| (a, t)));
    Second {
        lost: armies.iter().map(|army| army.losses(w).1).sum(),
        towns: towns.map(|(a, (id, rect))| town(a, *id, rect)).collect(),
    }
}

/// When a town was decided, and which one: the last that was taken, else the thick of the last
/// fight beside one.
fn town(seconds: &[Second]) -> Option<(usize, usize)> {
    let count = seconds.first()?.towns.len();
    let fell = |t: usize| {
        let at = (1..seconds.len())
            .rev()
            .find(|&s| seconds[s].towns[t].taken && !seconds[s - 1].towns[t].taken)?;
        // What is gone is shown while it still stood.
        Some((at - usize::from(seconds[at].towns[t].gone), t))
    };
    if let Some(taken) = (0..count).filter_map(fell).max() {
        return Some(taken);
    }
    let fighting = |s: usize, t: usize| seconds[s].towns[t].fighting;
    let last = |t: usize| (0..seconds.len()).rev().find(|&s| fighting(s, t) > 0);
    let (end, t) = (0..count).filter_map(|t| Some((last(t)?, t))).max()?;
    let (mut thick, mut seen) = (end, end);
    for s in (0..end).rev() {
        if seen - s > PAUSE {
            break;
        }
        if fighting(s, t) > 0 {
            seen = s;
        }
        if fighting(s, t) > fighting(thick, t) {
            thick = s;
        }
    }
    Some((thick, t))
}

/// The second in which most was lost. Where nobody fell, the one in which the goal was reached,
/// else the last.
fn fight(seconds: &[Second], reached: Option<usize>) -> usize {
    let last = seconds.len().saturating_sub(1);
    let fell = |second: usize| {
        seconds[(second + AROUND).min(last)].lost - seconds[second.saturating_sub(AROUND)].lost
    };
    let most = (0..seconds.len()).max_by(|&a, &b| fell(a).total_cmp(&fell(b)).then(b.cmp(&a)));
    match most {
        Some(second) if fell(second) > 0. => second,
        _ => reached.unwrap_or(last).min(last),
    }
}

/// A place in tiles.
type At = [f64; 2];

fn of(tile: TileCoord) -> At {
    [f64::from(tile.x) + 0.5, f64::from(tile.y) + 0.5]
}

fn at(position: WorldPosition) -> At {
    [position.x, position.y].map(|v| f64::from(v) / f64::from(FIXED_SUBUNITS_PER_TILE))
}

/// The man in the middle of the fight, or of the first army where nobody fights.
fn thick(w: &GameWorld, armies: &[Army]) -> Option<At> {
    let men = |army: &Army| -> Vec<_> { army.soldiers().filter_map(|id| w.unit(id)).collect() };
    let all: Vec<_> = armies.iter().flat_map(men).filter(|u| u.hp > 0).collect();
    let mut shown: Vec<_> = all.iter().filter(|u| u.attack_target.is_some()).collect();
    if shown.is_empty() {
        let first = all.first()?.player;
        shown = all.iter().filter(|u| u.player == first).collect();
    }
    // Who has the most others near him: a mean could lie between two fights.
    let near = |at: WorldPosition| {
        let close = |to: WorldPosition| {
            (at.x - to.x).abs().max((at.y - to.y).abs()) < 5 * FIXED_SUBUNITS_PER_TILE
        };
        shown.iter().filter(|u| close(u.position)).count()
    };
    let middle = shown.iter().max_by_key(|u| (near(u.position), u.id))?;
    Some(at(middle.position))
}

/// The middle, as the screen shows it, of everybody, every town and every goal.
fn whole(w: &GameWorld, armies: &[Army]) -> Option<At> {
    let places = |army: &Army| {
        let boats = army.boats.iter().map(|boat| boat.0);
        let men = army.soldiers().chain(boats).filter_map(|id| w.unit(id));
        let mut places: Vec<_> = men.map(|u| at(u.position)).collect();
        places.extend(army.towns.iter().map(|(_, rect)| of(middle(rect))));
        places.push(of(army.goal));
        places
    };
    let all: Vec<_> = armies.iter().flat_map(places).collect();
    let between = |side: fn(&At) -> f64| {
        let values = || all.iter().map(side);
        let (low, high) = (
            values().min_by(f64::total_cmp)?,
            values().max_by(f64::total_cmp)?,
        );
        Some(f64::midpoint(low, high))
    };
    let (across, down) = (between(|p| p[0] - p[1])?, between(|p| p[0] + p[1])?);
    Some([f64::midpoint(down, across), f64::midpoint(down, -across)])
}

struct Moment {
    name: &'static str,
    at: At,
    world: Vec<u8>,
}

fn moments(
    fresh: impl Fn() -> Result<GameWorld, BoxError>,
    (field, scene, job): (&Field, &Scene, trial::Job),
    civilisations: Option<&Civilisations>,
    hash: [u8; 32],
) -> Result<Vec<Moment>, BoxError> {
    let mut all = Vec::new();
    let mut note = |_, w: &GameWorld, armies: &[Army]| all.push(second(w, armies));
    let played = (field, scene, job, civilisations);
    let row = watch(fresh()?, played, &mut note)?;
    let hz = u64::from(aoe_server::Config::DEFAULT_SIM_HZ);
    let reached = row.grades[0].held.map(|tick| (tick / hz) as usize);
    // The first second sets the companies up. The moments stand apart even in a short game.
    let asked = |goal| matches!(goal, Goal::Take | Goal::Keep | Goal::Retake);
    let town = (scene.sides.iter().any(|side| asked(side.goal))).then(|| town(&all));
    let town = town.flatten();
    let decision = town
        .map_or_else(|| fight(&all, reached), |(second, _)| second)
        .max(3);
    let seconds = [1, 1 + decision / 2, decision];
    let mut kept = Vec::new();
    let mut keep = |second: u64, w: &GameWorld, armies: &[Army]| {
        let Some(i) = seconds.iter().position(|&s| s as u64 == second) else {
            return;
        };
        let towns = || armies.iter().flat_map(|army| &army.towns);
        let at = match (i, town) {
            (0, _) => whole(w, armies),
            (2, Some((_, t))) => towns().nth(t).map(|(_, rect)| of(middle(rect))),
            _ => thick(w, armies),
        };
        if let (Some(mut world), Some(at)) = (w.snapshot(hash), at) {
            let named = w.civilisation_refs();
            if named.is_some() {
                world.take_civilisations();
            }
            let name = NAMES[i];
            kept.push(postcard::to_allocvec(&(named, world)).map(|world| Moment {
                name,
                at,
                world,
            }));
        }
    };
    watch(fresh()?, played, &mut keep)?;
    let kept = kept.into_iter().collect::<Result<Vec<_>, _>>()?;
    if kept.len() < NAMES.len() {
        return Err(format!("only {} moments of {}", kept.len(), scene.kind).into());
    }
    Ok(kept)
}

type Played<'a> = (&'a Field, &'a Scene, trial::Job, Option<&'a Civilisations>);

fn watch(
    world: GameWorld,
    (field, scene, job, civilisations): Played,
    look: &mut dyn FnMut(u64, &GameWorld, &[Army]),
) -> Result<trial::Row, BoxError> {
    trial::watch(world, field, scene, job, civilisations, false, look)
}

async fn write(
    plan: &HeadlessPlan,
    cut: TileRect,
    moment: &Moment,
    folder: &Path,
) -> Result<(), BoxError> {
    let game = HeadlessMatch::from_snapshot(plan, &moment.world, Some(cut), None).await?;
    (game.gameplay().save_moment(folder, BTreeMap::new()).await).map_err(|e| e.to_string())?;
    let about = json!({
        "x": moment.at[0],
        "y": moment.at[1],
        "size": [cut.width(), cut.height()],
    });
    fs::write(folder.join("about.json"), about.to_string())?;
    fs::write(folder.join("cut.json"), serde_json::to_vec(&cut)?)?;
    Ok(())
}

/// Save the moments of every scene, or of `kinds`, that is not in the list `pictured` as it is now.
/// A scene that cannot be saved is named and left out.
pub(super) fn save(out: &Path, pictured: Option<&Path>, kinds: &[String]) -> Result<(), BoxError> {
    let had: BTreeMap<String, String> = match pictured {
        Some(path) => serde_json::from_slice(&fs::read(path)?)?,
        None => BTreeMap::new(),
    };
    let (stage, world) = ground::load()?;
    let source = ground::source(&world)?;
    let civilisations = Civilisations::installed()?;
    let known = civilisations.as_ref();
    let plan = HeadlessPlan {
        package_directory: PathBuf::from(".cache/benchmark/map"),
        map_hash: stage.package_hash.clone(),
        seats: 0,
        seed: 0,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: civilisations.clone(),
    };
    let hash = digest(&stage.package_hash).ok_or("no digest of the map")?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    fs::create_dir_all(out)?;
    let mut made = BTreeMap::new();
    for league in [League::Captains, League::Generals] {
        let all = scene::all(league)?;
        let asked = asked(league)?;
        let due = |scene: &Scene| {
            (kinds.is_empty() || kinds.contains(&scene.kind))
                && had.get(&scene.kind) != asked.get(&scene.kind)
        };
        let grounds: BTreeSet<_> = all.iter().filter(|s| due(s)).map(|s| s.ground).collect();
        let holds = |cut: &GameWorld, ground, field: &Field, index| {
            site::holds(source, cut, &all, ground, field, index, known)
        };
        let fields = ground::draw(&stage, &world, known, &grounds, 1, holds)?;
        for (i, scene) in all.iter().enumerate().filter(|(_, scene)| due(scene)) {
            let field = &fields[&scene.ground][0];
            let job = trial::jobs(i, scene, 0, 0, &[Who::Today])[0];
            let fresh = || {
                let cut = GameWorld::from_generator_cut(source, field.rect, Seed(job.seed));
                cut.map_err(BoxError::from)
            };
            let folder = |name: &str| out.join(format!("{}-{name}", scene.kind));
            let saved = moments(fresh, (field, scene, job), known, hash).and_then(|moments| {
                for moment in &moments {
                    runtime.block_on(write(&plan, field.rect, moment, &folder(moment.name)))?;
                }
                Ok(())
            });
            match saved {
                Ok(()) => {
                    made.insert(scene.kind.clone(), asked[&scene.kind].clone());
                    println!("{} saved", scene.kind);
                }
                Err(error) => {
                    // The log on GitHub is public and gets no reason (make/geodata.mk).
                    println!("{} is left out", scene.kind);
                    eprintln!("{error}");
                    for name in NAMES {
                        let _ = fs::remove_dir_all(folder(name));
                    }
                }
            }
        }
    }
    fs::write(out.join("scenes.json"), serde_json::to_vec(&made)?)?;
    Ok(())
}

fn digest(hex: &str) -> Option<[u8; 32]> {
    let byte = |i: usize| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok();
    let bytes: Vec<u8> = (0..32).map(byte).collect::<Option<_>>()?;
    bytes.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(
        count: usize,
        lost: impl Fn(usize) -> f64,
        town: impl Fn(usize) -> Town,
    ) -> Vec<Second> {
        let second = |s| Second {
            lost: lost(s),
            towns: vec![Town::default(), town(s)],
        };
        (0..count).map(second).collect()
    }

    #[test]
    fn the_decision_is_where_most_men_fell_else_where_the_goal_was_reached() {
        let town = |_| Town::default();
        let lost = |s| f64::from(u8::from(s >= 10)) + 9. * f64::from(u8::from(s >= 40));
        assert!((37..=42).contains(&fight(&seconds(60, lost, town), Some(50))));
        let calm = seconds(60, |_| 0., town);
        assert_eq!(fight(&calm, Some(44)), 44);
        assert_eq!(fight(&calm, None), 59);
        assert_eq!(fight(&[], Some(3)), 0);
    }

    #[test]
    fn a_town_is_shown_as_it_is_taken_else_in_the_thick_of_the_last_fight_for_it() {
        let taken = |gone| {
            seconds(
                60,
                |_| 0.,
                move |s| Town {
                    taken: s >= 30,
                    gone: gone && s >= 30,
                    fighting: usize::from(s < 5) * 90,
                },
            )
        };
        assert_eq!(town(&taken(false)), Some((30, 1)));
        assert_eq!(town(&taken(true)), Some((29, 1)), "while it still stands");
        let held = seconds(
            60,
            |_| 0.,
            |s| Town {
                fighting: match s {
                    2 => 90,
                    40 => 7,
                    36 | 45 => 3,
                    _ => 0,
                },
                ..Town::default()
            },
        );
        assert_eq!(town(&held), Some((40, 1)));
        assert_eq!(town(&seconds(60, |_| 0., |_| Town::default())), None);
        assert_eq!(town(&[]), None);
    }

    #[test]
    fn every_scene_of_both_tournaments_has_a_name_of_its_own() {
        let mut kinds = BTreeSet::new();
        let mut prints = BTreeSet::new();
        for league in [League::Captains, League::Generals] {
            let asked = asked(league).unwrap();
            assert_eq!(asked.len(), scene::all(league).unwrap().len());
            for (kind, print) in asked {
                assert!(kinds.insert(kind) && prints.insert(print));
            }
        }
    }

    #[test]
    fn a_digest_is_64_digits() {
        assert_eq!(digest(&"0f".repeat(32)), Some([15; 32]));
        assert!(digest("0f").is_none() && digest(&"xy".repeat(32)).is_none());
    }
}
