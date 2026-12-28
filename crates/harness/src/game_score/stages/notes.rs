//! Small notes of the whole map, written while the nightly game plays, for the film of the night
//! (docs/scale/nightly-film.md). A note says who holds which square of the map, where soldiers
//! stand and fight, and how strong each realm is; it holds no original art and no single unit. The
//! file starts with one line about the game and its land, then has one line a note.
use super::Result;
use aoe_core::PlayerId;
use aoe_server::HeadlessMatch;
use aoe_simulation::{GameWorld, UnitKind, UnitTask};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

mod battles;
pub(crate) mod moments;

pub(crate) const FILE: &str = "notes.jsonl";
/// Ticks between two notes: ten seconds of the game.
const EVERY: u64 = 100;
/// Side of the squares, in tiles.
const SQUARE: i32 = 16;
/// Fewer soldiers of one realm on a square are not noted.
const FEWEST: usize = 3;

/// The notes of one game, over all its legs.
pub(super) struct Notes {
    file: BufWriter<File>,
    columns: i32,
    /// Who held each square at the last note; a note says only what changed.
    held: BTreeMap<i32, u16>,
    scores: Scores,
    /// Saves for the film; none when nobody will film them.
    moments: Option<moments::Moments>,
    spent: Duration,
    count: u64,
}

/// The game a file of notes is about.
pub(super) struct About<'a> {
    pub(super) names: Option<BTreeMap<PlayerId, String>>,
    pub(super) name: &'a str,
    pub(super) packages: &'a Path,
    pub(super) package_hash: &'a str,
    /// Ticks between two saves for the film, and the game's last tick; none when nobody films it.
    pub(super) moments: Option<(u64, u64)>,
}

impl Notes {
    /// Starts the file of a fresh game, or goes on with the one the leg before left in `out`.
    pub(super) async fn open(
        out: &Path,
        about: About<'_>,
        game: &HeadlessMatch,
        resumed: bool,
    ) -> Result<Self> {
        std::fs::create_dir_all(out)?;
        let path = out.join(FILE);
        let width = game
            .gameplay()
            .inspect_scale_world(|world| world.config().width_tiles)
            .await;
        let columns = (width + SQUARE - 1) / SQUARE;
        let goes_on = resumed && path.is_file();
        let names = if goes_on {
            first_names(&path)?
        } else {
            about.names.unwrap_or_else(|| game.realm_names())
        };
        let scores = Scores {
            before: goes_on.then(|| last_scores(&path)).transpose()?.flatten(),
            lost: BTreeMap::new(),
        };
        let file = if goes_on {
            OpenOptions::new().append(true).open(&path)?
        } else {
            File::create(&path)?
        };
        let mut notes = Self {
            file: BufWriter::new(file),
            columns,
            held: BTreeMap::new(),
            scores,
            moments: about
                .moments
                .map(|(every, last)| moments::Moments::open(out, every, last, names.clone())),
            spent: Duration::ZERO,
            count: 0,
        };
        if !goes_on {
            let land = HeadlessMatch::land_picture(about.packages, about.package_hash).await?;
            let head = head(about.name, columns, &names, &land);
            notes.line(&head)?;
        }
        Ok(notes)
    }

    fn line(&mut self, value: &Value) -> Result<()> {
        serde_json::to_writer(&mut self.file, value)?;
        self.file.write_all(b"\n")?;
        Ok(())
    }

    /// Notes the world at `tick` of the game, when a note is due.
    pub(super) async fn take(&mut self, game: &HeadlessMatch, tick: u64) -> Result<()> {
        if !tick.is_multiple_of(EVERY) {
            return Ok(());
        }
        let began = Instant::now();
        let mut seen = game
            .gameplay()
            .inspect_scale_world(|world| Seen::of(world, self.columns))
            .await;
        self.spent += began.elapsed();
        if let Some(moments) = &mut self.moments {
            moments.take(game, &seen, self.columns, tick).await;
        }
        let began = Instant::now();
        self.scores.go_on(&mut seen.realms);
        let note = seen.note(tick, self.count == 0, &self.held);
        self.held = seen.held;
        self.line(&note)?;
        self.count += 1;
        self.spent += began.elapsed();
        Ok(())
    }

    /// Ends the file of this leg and says what the notes cost of `played`.
    pub(super) fn end(mut self, out: &Path, played: Duration) -> Result<()> {
        self.file.flush()?;
        let path: PathBuf = out.join(FILE);
        eprintln!(
            "benchmark-stages: {} map notes took {:.1} s of {:.0} s ({:.2} %), {FILE} holds {:.1} MB",
            self.count,
            self.spent.as_secs_f64(),
            played.as_secs_f64(),
            self.spent.as_secs_f64() * 100.0 / played.as_secs_f64().max(1.0),
            std::fs::metadata(path)?.len() as f64 / 1e6
        );
        Ok(())
    }
}

/// Keeps each realm's score in one line over all legs. A leg starts from a list, which knows no
/// kills, no single technology and nobody's surrender, so the same realm scores less there.
#[derive(Default)]
struct Scores {
    /// The scores of the last note of the leg before, until this leg's first note.
    before: Option<BTreeMap<u16, u64>>,
    /// What each realm's score lost between the legs; none for a realm that was gone.
    lost: BTreeMap<u16, Option<i64>>,
}

impl Scores {
    fn go_on(&mut self, realms: &mut BTreeMap<u16, [u64; 3]>) {
        if let Some(before) = self.before.take() {
            for (id, realm) in realms.iter() {
                let lost = before.get(id).map(|&b| b as i64 - realm[2] as i64);
                self.lost.insert(*id, lost);
            }
        }
        realms.retain(|id, realm| match self.lost.get(id) {
            Some(None) => false,
            Some(Some(lost)) => {
                realm[2] = (realm[2] as i64 + lost).max(1) as u64;
                true
            }
            None => true,
        });
    }
}

/// Each realm's score in the last note of the file; none when there is no note yet.
fn last_scores(path: &Path) -> Result<Option<BTreeMap<u16, u64>>> {
    let text = std::fs::read_to_string(path)?;
    let mut notes = text.lines().skip(1).collect::<Vec<_>>().into_iter().rev();
    // A torn last line is passed over, as the film does.
    let Some(note) = notes.find_map(|line| serde_json::from_str::<Value>(line).ok()) else {
        return Ok(None);
    };
    let realms = note["realms"].as_array().into_iter().flatten();
    Ok(Some(
        realms
            .filter_map(|realm| Some((realm[0].as_u64()? as u16, realm[3].as_u64()?)))
            .collect(),
    ))
}

/// The names of the realms in the head of a file of notes.
fn first_names(path: &Path) -> Result<BTreeMap<PlayerId, String>> {
    let text = std::fs::read_to_string(path)?;
    let head: Value = serde_json::from_str(text.lines().next().unwrap_or_default())?;
    let names = head["names"].as_array().into_iter().flatten().zip(0..);
    Ok(names
        .filter_map(|(name, id)| Some((PlayerId(id), name.as_str()?.to_owned())))
        .collect())
}

fn head(name: &str, columns: i32, names: &BTreeMap<PlayerId, String>, land: &[u8]) -> Value {
    let realms = names.keys().map(|id| id.0 + 1).max().unwrap_or(0);
    // Nobody watches as realm 0 here: every realm wears its own colour.
    let colour = |id| aoe_rendering::player_colour(PlayerId(id), PlayerId(0), [65, 145, 245]);
    let named = |id| names.get(&PlayerId(id));
    json!({
        "name": name,
        "day": day(super::days_since_1970()),
        "night": &crate::ship::lock::utc(super::days_since_1970()*86_400)[..10],
        "columns": columns,
        "names": (0..realms).map(named).collect::<Vec<_>>(),
        "colours": (0..=u16::from(u8::MAX)).map(colour).collect::<Vec<_>>(),
        "land": base64(land),
    })
}

/// `25 December 2026`, of the days since 1970.
fn day(days: u64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let iso = crate::ship::lock::utc(days * 86_400);
    let part = |range: std::ops::Range<usize>| iso.get(range).and_then(|text| text.parse().ok());
    let (year, month, day): (usize, usize, usize) = (
        part(0..4).unwrap_or(0),
        part(5..7).unwrap_or(1),
        part(8..10).unwrap_or(1),
    );
    let month = MONTHS.get(month.wrapping_sub(1)).unwrap_or(&"");
    format!("{day} {month} {year}")
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |n: usize| u32::from(three.get(n).copied().unwrap_or(0));
        let bits = (at(0) << 16) | (at(1) << 8) | at(2);
        for n in 0..4 {
            text.push(if n <= three.len() {
                char::from(LETTERS[((bits >> (18 - 6 * n)) & 63) as usize])
            } else {
                '='
            });
        }
    }
    text
}

fn soldier(kind: UnitKind) -> bool {
    kind.needs_food_upkeep() && kind != UnitKind::Monk
}

/// The world as a note sees it.
#[derive(Default)]
struct Seen {
    held: BTreeMap<i32, u16>,
    /// Soldiers of a realm on a square.
    men: BTreeMap<(i32, u16), usize>,
    fights: BTreeMap<i32, usize>,
    /// People, soldiers and score of every realm that has anything left.
    realms: BTreeMap<u16, [u64; 3]>,
}

impl Seen {
    fn of(world: &GameWorld, columns: i32) -> Self {
        let mut seen = Self::default();
        let square = |x: i32, y: i32| {
            let on = |tile: i32| (tile / SQUARE).clamp(0, columns - 1);
            on(y) * columns + on(x)
        };
        let mut built: BTreeMap<i32, BTreeMap<u16, usize>> = BTreeMap::new();
        for building in world.buildings().filter(|b| b.hp > 0) {
            let corner = building.footprint.min;
            let here = built.entry(square(corner.x, corner.y)).or_default();
            *here.entry(building.player.0).or_default() += 1;
            seen.realms.entry(building.player.0).or_default();
        }
        for (at, realms) in built {
            // The most buildings hold a square; of equals the lower number.
            let most = realms
                .iter()
                .max_by_key(|(id, count)| (**count, std::cmp::Reverse(**id)));
            if let Some((&id, _)) = most {
                seen.held.insert(at, id);
            }
        }
        for unit in world.units().filter(|unit| unit.hp > 0) {
            let count = world.file_size(unit.id);
            let tile = unit.position.tile_floor();
            let at = square(tile.x, tile.y);
            let realm = seen.realms.entry(unit.player.0).or_default();
            realm[0] += count as u64;
            if soldier(unit.kind) {
                realm[1] += count as u64;
                *seen.men.entry((at, unit.player.0)).or_default() += count;
                // The task also covers the walk to the target; only who stands there fights.
                if unit.task == UnitTask::Attacking && !unit.moving {
                    *seen.fights.entry(at).or_default() += count;
                }
            }
        }
        for (id, parts) in world.player_scores(seen.realms.keys().map(|&id| PlayerId(id))) {
            if let Some(realm) = seen.realms.get_mut(&id.0) {
                realm[2] = parts.iter().map(|&part| u64::from(part)).sum();
            }
        }
        // A realm that gave up may leave walls behind; the film counts it as gone.
        seen.realms.retain(|_, realm| realm[2] > 0);
        seen
    }

    /// One line: `whole` says that `land` names every held square, not only the changed ones.
    fn note(&self, tick: u64, whole: bool, before: &BTreeMap<i32, u16>) -> Value {
        let taken = self
            .held
            .iter()
            .filter(|(at, id)| whole || before.get(at) != Some(id))
            .map(|(&at, &id)| (at, i32::from(id)));
        let left = before
            .keys()
            .filter(|at| !whole && !self.held.contains_key(at))
            .map(|&at| (at, -1));
        let men = self.men.iter().filter(|(_, count)| **count >= FEWEST);
        json!({
            "tick": tick,
            "whole": whole,
            "realms": self.realms.iter().map(|(&id, &[people, soldiers, score])| {
                [u64::from(id), people, soldiers, score]
            }).collect::<Vec<_>>(),
            "land": taken.chain(left).collect::<Vec<_>>(),
            "men": men.map(|(&(at, id), &count)| (at, id, count)).collect::<Vec<_>>(),
            "fights": self.fights.iter().collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_travels_as_base64_and_the_day_reads_like_a_date() {
        for (bytes, text) in [
            (&b"M"[..], "TQ=="),
            (b"Ma", "TWE="),
            (b"Man", "TWFu"),
            (b"", ""),
        ] {
            assert_eq!(base64(bytes), text);
        }
        assert_eq!(day(0), "1 January 1970");
        assert_eq!(day(20_812), "25 December 2026");
    }

    #[test]
    fn a_note_names_only_the_squares_that_changed_hands() {
        let before = BTreeMap::from([(1, 0), (2, 0), (3, 7)]);
        let seen = Seen {
            held: BTreeMap::from([(1, 0), (2, 5), (4, 7)]),
            men: BTreeMap::from([((9, 5), 12), ((9, 7), 2)]),
            ..Seen::default()
        };
        let note = seen.note(100, false, &before);
        assert_eq!(note["land"], json!([[2, 5], [4, 7], [3, -1]]));
        assert_eq!(note["men"], json!([[9, 5, 12]]), "two men are no army");
        let whole = seen.note(100, true, &before);
        assert_eq!(whole["land"], json!([[1, 0], [2, 5], [4, 7]]));
    }

    #[test]
    fn a_new_leg_goes_on_with_the_scores_of_the_leg_before() {
        let out = tempfile::tempdir().unwrap();
        let path = out.path().join(FILE);
        let note = json!({"tick": 100, "realms": [[0, 5, 2, 900], [1, 5, 2, 400]]});
        std::fs::write(&path, format!("{{}}\n{note}\n")).unwrap();
        let mut scores = Scores {
            before: last_scores(&path).unwrap(),
            ..Scores::default()
        };
        // Kills and technologies are not in the list the leg starts from; realm 2 had given up.
        let mut realms = BTreeMap::from([(0, [5, 2, 300]), (1, [5, 2, 350]), (2, [1, 1, 80])]);
        scores.go_on(&mut realms);
        assert_eq!(realms, BTreeMap::from([(0, [5, 2, 900]), (1, [5, 2, 400])]));
        let mut later = BTreeMap::from([(0, [6, 2, 340]), (2, [1, 1, 80])]);
        scores.go_on(&mut later);
        assert_eq!(
            later,
            BTreeMap::from([(0, [6, 2, 940])]),
            "what it earns now counts on"
        );
        std::fs::write(&path, "{}\n").unwrap();
        assert_eq!(last_scores(&path).unwrap(), None);
    }

    async fn small_game(maps: &Path) -> (String, HeadlessMatch) {
        let hash = HeadlessMatch::store_square_package(maps, 128, 5).unwrap();
        let plan = aoe_server::HeadlessPlan {
            package_directory: maps.to_owned(),
            map_hash: hash.clone(),
            seats: 2,
            seed: 5,
            late_game_percent: None,
            record_orders: false,
            human: false,
        };
        (hash, HeadlessMatch::start(&plan).await.unwrap())
    }

    /// The film once called one realm by two names (#3007): the game of a later leg does not know
    /// the names the realms started with, so its saves must take them from the notes.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_later_leg_saves_its_moments_under_the_names_of_the_notes() {
        let maps = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let (hash, game) = small_game(maps.path()).await;
        let head = json!({"names": ["Lindenwick", null, "Willowgate"]});
        std::fs::write(out.path().join(FILE), format!("{head}\n")).unwrap();
        let about = About {
            names: None,
            name: "Umbria",
            packages: maps.path(),
            package_hash: &hash,
            moments: Some((36_000, 72_000)),
        };
        let notes = Notes::open(out.path(), about, &game, true).await.unwrap();
        let names = [(0, "Lindenwick"), (2, "Willowgate")];
        let names = names.map(|(id, name)| (PlayerId(id), name.to_owned()));
        assert_ne!(game.realm_names(), BTreeMap::from(names.clone()));
        assert_eq!(notes.moments.unwrap().names, BTreeMap::from(names));
    }

    /// The film says who leads and who is left from these numbers, so they come from a real match.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_notes_of_a_match_name_its_realms_and_their_ground() {
        let maps = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let (hash, game) = small_game(maps.path()).await;
        for resumed in [false, true] {
            let about = About {
                names: None,
                name: "Umbria",
                packages: maps.path(),
                package_hash: &hash,
                moments: None,
            };
            let mut notes = Notes::open(out.path(), about, &game, resumed)
                .await
                .unwrap();
            for tick in 1..=200 {
                notes.take(&game, tick).await.unwrap();
            }
            notes.end(out.path(), Duration::from_secs(1)).unwrap();
        }
        let text = std::fs::read_to_string(out.path().join(FILE)).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 5, "one head, and two notes of each leg");
        assert_eq!(lines[0]["name"], "Umbria");
        assert_eq!(lines[0]["columns"], 8);
        assert_eq!(lines[0]["names"].as_array().unwrap().len(), 2);
        let first = first_names(&out.path().join(FILE)).unwrap();
        assert_eq!(first, game.realm_names(), "what a later leg calls them");
        assert!(lines[0]["land"].as_str().unwrap().starts_with("QVdNT"));
        for (at, whole) in [(1, true), (2, false), (3, true)] {
            assert_eq!(lines[at]["whole"], whole);
            assert_eq!(lines[at]["realms"].as_array().unwrap().len(), 2);
        }
        let owners: Vec<i64> = lines[1]["land"]
            .as_array()
            .unwrap()
            .iter()
            .map(|square| square[1].as_i64().unwrap())
            .collect();
        assert!(owners.contains(&0) && owners.contains(&1), "{owners:?}");
    }
}
