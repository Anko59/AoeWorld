//! Saves of the night's game for its film (docs/scale/nightly-film.md): some at fixed times, and
//! its largest battles. A save is as private as a stage list: it stays in the caches of the
//! nightly run. It names its map and holds neither the map nor any art.
use super::{
    SQUARE, Seen,
    battles::{Battles, near},
};
use crate::game_score::stages::Result;
use aoe_core::PlayerId;
use aoe_server::{Config, GameplayService, HeadlessMatch};
use aoe_simulation::GameWorld;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

pub(crate) const FOLDER: &str = "moments";
/// Battles kept of one night; the film shows the best three.
const KEPT: usize = 5;
/// The first moment, once every realm stands. The others come at a fixed distance.
const START: u64 = 1_200;
/// Ticks a moment can be watched: two minutes in which the film looks for the best of a battle, and
/// the seconds it shows.
const TICKS: u64 = 1_400;
/// Two saves of one place within this many ticks show the same battle.
const SAME: u64 = 6_000;

/// One kept moment; its folder is named `<tick>-<square>-<size>`, so that the next leg reads it
/// from the name. A moment at a fixed time has no battle: square and size are zero.
#[derive(Clone, Debug, PartialEq)]
struct Moment {
    tick: u64,
    square: i32,
    size: usize,
}

impl Moment {
    fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split('-');
        let moment = Self {
            tick: parts.next()?.parse().ok()?,
            square: parts.next()?.parse().ok()?,
            size: parts.next()?.parse().ok()?,
        };
        parts.next().is_none().then_some(moment)
    }

    fn name(&self) -> String {
        format!("{}-{}-{}", self.tick, self.square, self.size)
    }
}

pub(super) struct Moments {
    folder: PathBuf,
    battles: Battles,
    kept: Vec<Moment>,
    /// Ticks between two moments that are saved whatever happens.
    every: u64,
    last: u64,
    /// The names the realms started with, which a later leg does not know.
    pub(super) names: BTreeMap<PlayerId, String>,
}

fn kept_in(folder: &Path) -> Vec<Moment> {
    let mut kept: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Moment::parse(entry.file_name().to_str()?))
        .collect();
    kept.sort_by_key(|moment| (moment.tick, moment.square));
    kept
}

/// The two realms at war with each other of which the smaller has the most men, the larger first;
/// none when all of `sides`, the most men first, are at peace.
fn enemies(sides: &[(u16, usize)], at_war: impl Fn(u16, u16) -> bool) -> Vec<(u16, usize)> {
    for (n, &small) in sides.iter().enumerate() {
        if let Some(&large) = sides[..n].iter().find(|large| at_war(large.0, small.0)) {
            return vec![large, small];
        }
    }
    Vec::new()
}

/// Where the film looks: the middle of each realm's densest square of buildings, and the two
/// sides of the battle on and round `square`.
fn about(world: &GameWorld, seen: &Seen, columns: i32, moment: &Moment) -> Value {
    let mut built = BTreeMap::<(u16, i32, i32), (i64, i64, i64)>::new();
    for building in world.buildings().filter(|building| building.hp > 0) {
        let at = building.footprint.min;
        let here = built
            .entry((building.player.0, at.y / SQUARE, at.x / SQUARE))
            .or_default();
        *here = (
            here.0 + 1,
            here.1 + i64::from(at.x),
            here.2 + i64::from(at.y),
        );
    }
    let mut homes = BTreeMap::<u16, (i64, i64, i64)>::new();
    for ((realm, ..), here) in built {
        let home = homes.entry(realm).or_insert(here);
        if here.0 > home.0 {
            *home = here;
        }
    }
    let mut sides = BTreeMap::<u16, usize>::new();
    if moment.size > 0 {
        for (&(square, realm), &men) in &seen.men {
            let across = (square % columns - moment.square % columns).abs();
            if across.max((square / columns - moment.square / columns).abs()) <= 1 {
                *sides.entry(realm).or_default() += men;
            }
        }
    }
    let mut sides: Vec<_> = sides.into_iter().collect();
    sides.sort_by_key(|&(realm, men)| (std::cmp::Reverse(men), realm));
    let sides = enemies(&sides, |a, b| world.at_war(PlayerId(a), PlayerId(b)));
    let at = [moment.square % columns, moment.square / columns];
    let at = at.map(|at| at * SQUARE + SQUARE / 2);
    json!({
        "tick": moment.tick,
        "clock": world.tick().0,
        "size": moment.size,
        "tiles": columns * SQUARE,
        "at": at,
        "sides": sides,
        "homes": homes
            .into_iter()
            .map(|(realm, (count, x, y))| (realm, x / count, y / count))
            .collect::<Vec<_>>(),
    })
}

impl Moments {
    /// Goes on with what the leg before kept in `out`.
    pub(super) fn open(
        out: &Path,
        every: u64,
        last: u64,
        names: BTreeMap<PlayerId, String>,
    ) -> Self {
        let folder = out.join(FOLDER);
        let kept = kept_in(&folder);
        Self {
            folder,
            battles: Battles::default(),
            kept,
            every: every.max(1),
            last,
            names,
        }
    }

    /// Whether a moment is saved at `tick` whatever happens. The last one is that of the last note.
    fn always(&self, tick: u64) -> bool {
        tick == START || tick.is_multiple_of(self.every) || tick + super::EVERY == self.last
    }

    /// The kept battle that `new` takes the place of: the same one while it was smaller, else the
    /// smallest when all places are taken. `Err` when `new` is not worth it, as the remnant of a
    /// battle kept at its height.
    fn replaces(&self, new: &Moment, columns: i32) -> std::result::Result<Option<Moment>, ()> {
        let battles = || self.kept.iter().filter(|old| old.size > 0);
        let same = |old: &&Moment| {
            near(old.square, new.square, columns) && new.tick.saturating_sub(old.tick) < SAME
        };
        if let Some(old) = battles().filter(same).max_by_key(|old| old.size) {
            return if old.size < new.size {
                Ok(Some(old.clone()))
            } else {
                Err(())
            };
        }
        if battles().count() < KEPT {
            return Ok(None);
        }
        match battles().min_by_key(|old| old.size) {
            Some(least) if least.size < new.size => Ok(Some(least.clone())),
            _ => Err(()),
        }
    }

    /// Saves the match at a fixed time, and when a battle is among the largest so far.
    pub(super) async fn take(
        &mut self,
        game: &HeadlessMatch,
        seen: &Seen,
        columns: i32,
        tick: u64,
    ) {
        self.battles.choose(seen, columns, tick);
        if self.always(tick) {
            let hour = Moment {
                tick,
                square: 0,
                size: 0,
            };
            self.keep(game, seen, columns, hour, None).await;
        }
        for (square, size) in self.battles.worth_saving() {
            let new = Moment { tick, square, size };
            if let Ok(old) = self.replaces(&new, columns) {
                self.keep(game, seen, columns, new, old).await;
            }
        }
    }

    /// A save that fails costs the film a scene and never the night its game.
    async fn keep(
        &mut self,
        game: &HeadlessMatch,
        seen: &Seen,
        columns: i32,
        new: Moment,
        old: Option<Moment>,
    ) {
        let began = Instant::now();
        let folder = self.folder.join(new.name());
        let about = game
            .gameplay()
            .inspect_scale_world(|world| about(world, seen, columns, &new))
            .await;
        let saved = match game
            .gameplay()
            .save_moment(&folder, self.names.clone())
            .await
        {
            Ok(()) => fs::write(folder.join("about.json"), about.to_string())
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = saved {
            eprintln!(
                "benchmark-stages: no moment kept at tick {}: {error}",
                new.tick
            );
            let _ = fs::remove_dir_all(folder);
            return;
        }
        if let Some(old) = old {
            let _ = fs::remove_dir_all(self.folder.join(old.name()));
            self.kept.retain(|kept| *kept != old);
        }
        eprintln!(
            "benchmark-stages: kept the moment of tick {} in {:.1} s",
            new.tick,
            began.elapsed().as_secs_f64()
        );
        self.kept.push(new);
    }
}

/// The pool archive carries the source terrain pages. A normal server builds
/// their province layer on opening the store. A replay opens just the one map.
pub(in crate::game_score) fn prepare_map(packages: &Path, hash: &str) -> Result<()> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid replay map digest".into());
    }
    let path = packages.join(format!("{hash}.json"));
    let package = aoe_server::read_package(&path)?;
    if package.content_hash_hex() != hash {
        return Err("the replay map differs from the saved game".into());
    }
    let atlas = aoe_map::ProvinceAtlas::file_name(hash);
    if !packages.join(&atlas).is_file() {
        println!("replay: rebuilding missing {atlas} from the cached terrain");
        aoe_server::bake_package_provinces(packages, &package)?;
    }
    aoe_server::verify_package(&path)?;
    println!("replay: verified {hash}.json, terrain and {atlas}");
    Ok(())
}

fn save_in(folder: &Path) -> Result<PathBuf> {
    fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "save"))
        .ok_or_else(|| "no save in the film moment".into())
}

/// Only the runner's disposable copy changes. The nightly cache stays untouched.
#[cfg(any(test, feature = "save-upgrade"))]
fn current_copy(folder: &Path) -> Result<()> {
    let save = save_in(folder)?;
    let temp = tempfile::tempdir_in(folder)?;
    let copy = crate::save_upgrade::league_copy(
        save.clone(),
        &fs::read(&save)?,
        temp.path().join("converted"),
    )?;
    if copy != save {
        fs::rename(copy.with_extension("json"), save.with_extension("json"))?;
        fs::rename(copy, save)?;
    }
    Ok(())
}

/// `night-moments`: every kept moment becomes a recording a server can show. One that cannot be
/// restored is taken out, and the film goes on without it.
pub(crate) fn run(directory: &Path, packages: &Path) -> Result<()> {
    let folder = directory.join(FOLDER);
    let moments = kept_in(&folder);
    let first = moments.first().ok_or("night-moments: no saved moments")?;
    let save = save_in(&folder.join(first.name()))?;
    let card: Value = serde_json::from_slice(&fs::read(save.with_extension("json"))?)?;
    prepare_map(
        packages,
        card["map_hash"].as_str().ok_or("missing film map digest")?,
    )?;
    println!("night-moments: {} saved moments", moments.len());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let mut ready = 0;
    for moment in moments {
        let own = folder.join(moment.name());
        #[cfg(any(test, feature = "save-upgrade"))]
        current_copy(&own)?;
        let hz = Config::DEFAULT_SIM_HZ;
        let made = runtime.block_on(GameplayService::record_moment(&own, packages, hz, TICKS));
        match made.map_err(|error| error.to_string()) {
            Ok(()) => ready += 1,
            Err(error) => {
                eprintln!(
                    "night-moments: the moment of tick {} is left out: {error}",
                    moment.tick
                );
                fs::remove_dir_all(&own)?;
            }
        }
    }
    println!("night-moments: {ready} moments can be filmed");
    if ready == 0 {
        return Err("night-moments: no playable save".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn film_restores_a_missing_province_layer_only_for_the_saved_map() {
        use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, ProvinceAtlas};
        let temp = tempfile::tempdir().unwrap();
        let package =
            MapPackage::new(MAP_GENERATOR_VERSION, MapRequest::default(), vec![]).unwrap();
        let hash = package.content_hash_hex();
        let manifest = temp.path().join(format!("{hash}.json"));
        let atlas = temp.path().join(ProvinceAtlas::file_name(&hash));
        fs::write(&manifest, serde_json::to_vec(&package).unwrap()).unwrap();
        fs::copy(
            &manifest,
            temp.path().join(format!("{}.json", "a".repeat(64))),
        )
        .unwrap();
        assert!(prepare_map(temp.path(), &"a".repeat(64)).is_err());
        assert!(!atlas.exists());
        assert!(aoe_server::verify_package(&manifest).is_err());
        prepare_map(temp.path(), &hash).unwrap();
        aoe_server::verify_package(&manifest).unwrap();
        fs::write(&atlas, "damaged").unwrap();
        assert!(prepare_map(temp.path(), &hash).is_err());
    }

    fn moment(tick: u64, square: i32, size: usize) -> Moment {
        Moment { tick, square, size }
    }

    #[test]
    fn a_moment_is_read_back_from_its_folder_name() {
        let out = tempfile::tempdir().unwrap();
        let folder = out.path().join(FOLDER);
        for name in ["900-5-40", "100-0-0", "not-a-moment", "1-2-3-4"] {
            fs::create_dir_all(folder.join(name)).unwrap();
        }
        let moments = Moments::open(out.path(), 36_000, 216_000, BTreeMap::new());
        assert_eq!(moments.kept, [moment(100, 0, 0), moment(900, 5, 40)]);
    }

    #[test]
    fn the_largest_battles_are_kept_each_once_and_at_its_height() {
        // Battles of 10, 20, 30 and 40 men, far from each other on a map of 40 squares a row.
        let mut moments = Moments {
            folder: PathBuf::new(),
            battles: Battles::default(),
            kept: (1..KEPT)
                .map(|n| moment(n as u64 * 100, n as i32 * 200, n * 10))
                .collect(),
            every: 36_000,
            last: 216_000,
            names: BTreeMap::new(),
        };
        moments.kept.push(moment(1_200, 0, 0));
        let replaces = |moments: &Moments, new| moments.replaces(&new, 40);
        assert_eq!(replaces(&moments, moment(1_900, 1_500, 12)), Ok(None));
        // The battle of square 600 grew, a square further: the later save takes its place.
        let grown = replaces(&moments, moment(1_900, 601, 60));
        assert_eq!(grown, Ok(Some(moment(300, 600, 30))));
        // What is left of it later does not, though a place is free.
        assert_eq!(replaces(&moments, moment(5_000, 600, 15)), Err(()));
        assert_eq!(replaces(&moments, moment(5_000, 600, 30)), Err(()));
        // Long after, it is another battle on the same ground.
        assert_eq!(replaces(&moments, moment(9_000, 600, 15)), Ok(None));
        moments.kept.push(moment(700, 1_200, 60));
        // All places are taken: the smallest battle goes, never a moment at a fixed time.
        let least = replaces(&moments, moment(9_000, 1_500, 12));
        assert_eq!(least, Ok(Some(moment(100, 200, 10))));
        assert_eq!(replaces(&moments, moment(9_000, 1_500, 9)), Err(()));
    }

    #[test]
    fn the_sides_of_a_battle_are_at_war_with_each_other() {
        let sides = [(1, 200), (2, 150), (3, 10)];
        // Realms 1 and 2 are allies against realm 3.
        let against = |a: u16, b: u16| (a == 3) != (b == 3);
        assert_eq!(enemies(&sides, against), [(1, 200), (3, 10)]);
        assert_eq!(enemies(&sides, |_, _| true), [(1, 200), (2, 150)]);
        assert_eq!(enemies(&sides, |_, _| false), []);
    }

    #[test]
    fn the_start_every_hour_and_the_last_note_are_always_kept() {
        let moments = Moments::open(Path::new(""), 36_000, 216_000, BTreeMap::new());
        let notes = (100..216_000).step_by(100);
        assert_eq!(
            notes
                .filter(|&tick| moments.always(tick))
                .collect::<Vec<_>>(),
            [1_200, 36_000, 72_000, 108_000, 144_000, 180_000, 215_900]
        );
    }
}
