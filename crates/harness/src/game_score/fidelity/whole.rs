//! A whole game: from a stage list of a nightly game every computer player plays on, in some games
//! with every unit in full, in others by the rules of land nobody looks at. Only here do the
//! computer players think, so a small difference early on may change all that follows.
use super::super::BoxError;
use super::games::{self, MINUTE, Stage};
use super::play::Run;
use super::scenarios::{Kind, SCENARIOS};
use super::scene::{everybody, share};
use aoe_core::{EntityId, PlayerId};
use aoe_server::HeadlessMatch;
use aoe_simulation::{BuildingKind, GameWorld, UnitKind, army_class};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// How many people each realm has.
type People = BTreeMap<PlayerId, u64>;

/// Ticks of a second.
const SECOND: u64 = MINUTE / 60;

fn soldiers(world: &GameWorld) -> BTreeSet<EntityId> {
    let all = everybody(world).into_iter();
    all.filter(|unit| army_class(unit.kind).is_some())
        .map(|unit| unit.id)
        .collect()
}

/// What is noted while a whole game is played.
pub(super) struct Watch {
    /// Every realm there was at the start: one that falls has brought something home too.
    seats: BTreeSet<PlayerId>,
    /// Food, wood, gold and stone brought home by all of them.
    pub brought: [u64; 4],
    /// The tick `brought` reaches to.
    booked: u64,
    villager_minutes: u64,
    /// Those alive at the last count.
    soldiers: BTreeSet<EntityId>,
    lost: usize,
    people: People,
    realms: usize,
    buildings: usize,
    homes: Vec<(EntityId, PlayerId)>,
    kept: usize,
    stores: [u64; 4],
    empty: [u64; 2],
    realm_minutes: u64,
    villagers: BTreeSet<EntityId>,
    villagers_lost: usize,
}

impl Watch {
    pub fn new(world: &GameWorld) -> Self {
        Self {
            seats: world
                .players()
                .map(|p| p.player)
                .chain(everybody(world).into_iter().map(|unit| unit.player))
                .collect(),
            brought: [0; 4],
            booked: world.tick().0,
            villager_minutes: 0,
            soldiers: soldiers(world),
            lost: 0,
            people: People::new(),
            realms: 0,
            buildings: 0,
            homes: world
                .buildings()
                .filter(|b| b.is_complete() && b.kind == BuildingKind::TownCenter)
                .map(|b| (b.id, b.player))
                .collect(),
            kept: 0,
            stores: [0; 4],
            empty: [0; 2],
            realm_minutes: 0,
            villagers: everybody(world)
                .into_iter()
                .filter(|u| u.kind == UnitKind::Villager)
                .map(|u| u.id)
                .collect(),
            villagers_lost: 0,
        }
    }

    /// After every tick. Who fell is counted every second: hardly anybody is born and killed
    /// within one. The world tells what the last twelve spans of five seconds brought: read in the
    /// last tick of a minute they are whole, and nothing is missed or counted twice.
    pub fn book(&mut self, world: &GameWorld) {
        let tick = world.tick().0;
        if tick.is_multiple_of(SECOND) {
            let mut now = BTreeSet::new();
            let mut villagers = BTreeSet::new();
            for u in everybody(world) {
                if u.kind == UnitKind::Villager {
                    villagers.insert(u.id);
                }
                if army_class(u.kind).is_some() {
                    now.insert(u.id);
                }
            }
            self.villagers_lost += self.villagers.difference(&villagers).count();
            self.villagers = villagers;
            self.lost += self.soldiers.difference(&now).count();
            self.soldiers = now;
        }
        if !(tick + 1).is_multiple_of(MINUTE) || tick <= self.booked {
            return;
        }
        self.booked = tick;
        for &player in &self.seats {
            for (sum, more) in self.brought.iter_mut().zip(world.recent_deliveries(player)) {
                *sum += more;
            }
        }
    }

    /// Once a minute.
    pub fn look(&mut self, world: &GameWorld) {
        self.people.clear();
        for unit in everybody(world) {
            *self.people.entry(unit.player).or_default() += 1;
            self.villager_minutes += u64::from(unit.kind == UnitKind::Villager);
        }
        let mut centers = BTreeSet::new();
        self.buildings = 0;
        for building in world.buildings().filter(|b| b.is_complete()) {
            self.buildings += 1;
            if building.kind == BuildingKind::TownCenter {
                centers.insert(building.player);
            }
        }
        self.realms = centers.len();
        self.kept = self
            .homes
            .iter()
            .filter(|&&(id, owner)| {
                world
                    .building(id)
                    .is_some_and(|b| b.hp > 0 && b.player == owner)
            })
            .count();
        self.stores = [0; 4];
        for player in world.players().filter(|p| self.seats.contains(&p.player)) {
            let stock = player.stockpile;
            for (sum, n) in
                self.stores
                    .iter_mut()
                    .zip([stock.food, stock.wood, stock.gold, stock.stone])
            {
                *sum += u64::from(n);
            }
            if centers.contains(&player.player) {
                self.realm_minutes += 1;
                self.empty[0] += u64::from(stock.food == 0);
                self.empty[1] += u64::from(stock.wood == 0);
            }
        }
    }

    pub fn figures(&self) -> BTreeMap<String, f64> {
        let minutes = self.villager_minutes.max(1) as f64;
        let brought = ["food", "wood", "gold", "stone"].into_iter();
        let brought = brought.zip(self.brought.map(|sum| sum as f64 / minutes));
        let counted = [
            ("lost", self.lost),
            ("soldiers", self.soldiers.len()),
            ("realms", self.realms),
            ("buildings", self.buildings),
            ("people", self.people.values().sum::<u64>() as usize),
        ];
        let economy = [
            ("held", share(self.kept, self.homes.len())),
            (
                "hungry",
                100.0 * self.empty[0] as f64 / self.realm_minutes.max(1) as f64,
            ),
            (
                "timber",
                100.0 * self.empty[1] as f64 / self.realm_minutes.max(1) as f64,
            ),
            ("villagers_lost", self.villagers_lost as f64),
        ];
        let stores = ["stored_food", "stored_wood", "stored_gold", "stored_stone"]
            .into_iter()
            .zip(self.stores.map(|n| n as f64));
        brought
            .chain(economy)
            .chain(stores)
            .chain(counted.map(|(id, count)| (id, count as f64)))
            .map(|(id, value)| (id.to_owned(), value))
            .collect()
    }
}

/// Processor time of all threads: a game is played on all of them.
fn cpu() -> Result<u64, BoxError> {
    let time = nix::time::clock_gettime(nix::time::ClockId::CLOCK_PROCESS_CPUTIME_ID)?;
    Ok(time.tv_sec() as u64 * 1_000_000_000 + time.tv_nsec() as u64)
}

async fn play(
    stage: &Stage,
    packages: &Path,
    minutes: u64,
    seed: u64,
    mut run: Run,
) -> Result<(Run, People), BoxError> {
    let started =
        HeadlessMatch::start_saved(&stage.start, None, packages, seed, &[], false).await?;
    let game = started.game;
    run.realm_names = game.realm_names();
    run.provinces = game.province_labels(packages, None).await;
    if !run.watched {
        game.gameplay().play_unwatched().await;
    }
    let mut watch = game.gameplay().inspect_scale_world(Watch::new).await;
    for minute in 0..minutes {
        let units = |world: &GameWorld| world.units().count() as u64;
        let units = game.gameplay().inspect_scale_world(units).await;
        if minute == 0 {
            run.units = units;
        }
        let from = cpu()?;
        for _ in 0..MINUTE {
            game.tick().await?;
            let book = |world: &GameWorld| watch.book(world);
            game.gameplay().inspect_scale_world(book).await;
        }
        run.cpu_ns += cpu()? - from;
        run.ticks += MINUTE;
        run.unit_ticks += units * MINUTE;
        let look = |world: &GameWorld| watch.look(world);
        game.gameplay().inspect_scale_world(look).await;
    }
    run.figures = watch.figures();
    Ok((run, watch.people))
}

/// Pairs of realms of which the same one has more people in both games, in percent of all pairs.
pub(super) fn agree(one: &People, other: &People) -> Option<f64> {
    let realms: BTreeSet<_> = one.keys().chain(other.keys()).collect();
    let realms: Vec<_> = realms.into_iter().collect();
    let people = |game: &People, realm: &PlayerId| game.get(realm).copied().unwrap_or(0);
    let (mut pairs, mut same) = (0, 0);
    for (n, a) in realms.iter().enumerate() {
        for b in &realms[n + 1..] {
            pairs += 1;
            let order = |game| people(game, a).cmp(&people(game, b));
            same += usize::from(order(one) == order(other));
        }
    }
    (pairs > 0).then(|| share(same, pairs))
}

/// How much alike the games of a stage are: the mean over all pairs of a watched game with another
/// watched one, and of an unwatched one with a watched. One number each way, kept by the first
/// game: the pairs share their games, so how far they lie apart says nothing about chance.
fn compare_order(played: &mut [(Run, People)]) {
    for watched in [true, false] {
        let mut alike = Vec::new();
        for (n, (run, people)) in played.iter().enumerate() {
            for (other, (full, others)) in played.iter().enumerate() {
                if run.watched == watched && full.watched && n != other {
                    alike.extend(agree(people, others));
                }
            }
        }
        let first = played.iter_mut().find(|(run, _)| run.watched == watched);
        if let Some((run, _)) = first.filter(|_| !alike.is_empty()) {
            let mean = alike.iter().sum::<f64>() / alike.len() as f64;
            run.figures.insert("order".to_owned(), mean);
        }
    }
}

/// Each stage list played `nudges` times both ways, one game after another, and what was played.
/// The computer players of each pair of games have a seed of their own. After every pair `save`
/// gets all games so far.
pub(super) fn play_all(
    stages: &[std::path::PathBuf],
    packages: &Path,
    minutes: u64,
    nudges: u64,
    seed: u64,
    save: impl Fn(&[Run], &[String]) -> Result<(), BoxError>,
) -> Result<(Vec<Run>, Vec<String>), BoxError> {
    let Some(scenario) = SCENARIOS.iter().position(|s| s.kind == Kind::Whole) else {
        return Ok(Default::default());
    };
    let (mut runs, mut told) = (Vec::new(), Vec::new());
    let runtime = games::runtime()?;
    for (moment, path) in stages.iter().enumerate() {
        let stage = if path.extension().is_some_and(|ext| ext == "save") {
            let hash = blake3::hash(&std::fs::read(path)?).to_hex().to_string();
            let start = runtime.block_on(aoe_server::saved_start::SavedStart::from_save(
                path, packages, hash,
            ))?;
            Stage {
                public: true,
                minute: start.list.tick / MINUTE,
                name: format!("whole draw {}", moment + 1),
                start,
            }
        } else {
            games::list(path)?
        };
        told.push(format!(
            "{}, from minute {} for {minutes} minutes",
            stage.name, stage.minute
        ));
        let before = runs.len();
        let mut played = Vec::new();
        for nudge in 0..nudges {
            for watched in [true, false] {
                let run = Run {
                    scenario,
                    moment,
                    nudge,
                    watched,
                    ..Run::default()
                };
                let game = play(&stage, packages, minutes, seed.wrapping_add(nudge), run);
                let (run, people) = runtime.block_on(game)?;
                println!(
                    "{} {} nudge {nudge} {}: {:.0} s of all cores, {:?}",
                    SCENARIOS[scenario].id,
                    stage.name,
                    if watched { "watched" } else { "unwatched" },
                    run.cpu_ns as f64 / 1e9,
                    run.figures
                );
                played.push((run, people));
            }
            compare_order(&mut played);
            runs.truncate(before);
            runs.extend(played.iter().map(|(run, _)| run.clone()));
            save(&runs, &told)?;
        }
    }
    Ok((runs, told))
}
