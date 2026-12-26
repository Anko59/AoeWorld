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
}

impl Watch {
    pub fn new(world: &GameWorld) -> Self {
        Self {
            seats: everybody(world).iter().map(|unit| unit.player).collect(),
            brought: [0; 4],
            booked: world.tick().0,
            villager_minutes: 0,
            soldiers: soldiers(world),
            lost: 0,
            people: People::new(),
            realms: 0,
            buildings: 0,
        }
    }

    /// After every tick. Who fell is counted every second: hardly anybody is born and killed
    /// within one. The world tells what the last twelve spans of five seconds brought: read in the
    /// last tick of a minute they are whole, and nothing is missed or counted twice.
    pub fn book(&mut self, world: &GameWorld) {
        let tick = world.tick().0;
        if tick.is_multiple_of(SECOND) {
            let now = soldiers(world);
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
        brought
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

/// Each stage list played `nudges` times both ways, one game after another, and what was played.
/// The computer players of each pair of games have a seed of their own.
pub(super) fn play_all(
    stages: &[std::path::PathBuf],
    packages: &Path,
    minutes: u64,
    nudges: u64,
    seed: u64,
) -> Result<(Vec<Run>, Vec<String>), BoxError> {
    let Some(scenario) = SCENARIOS.iter().position(|s| s.kind == Kind::Whole) else {
        return Ok(Default::default());
    };
    let (mut runs, mut told) = (Vec::new(), Vec::new());
    let runtime = games::runtime()?;
    for (moment, path) in stages.iter().enumerate() {
        let stage = games::list(path)?;
        let mut played = Vec::new();
        for (nudge, watched) in (0..nudges).flat_map(|nudge| [(nudge, true), (nudge, false)]) {
            let run = Run {
                scenario,
                moment,
                nudge,
                watched,
                ..Run::default()
            };
            let game = play(&stage, packages, minutes, seed + nudge, run);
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
        // How much alike two games are: each against the watched ones that are not itself.
        for n in 0..played.len() {
            let others = played.iter().enumerate();
            let others = others.filter(|(other, (run, _))| *other != n && run.watched);
            let alike: Vec<f64> = others
                .filter_map(|(_, (_, people))| agree(&played[n].1, people))
                .collect();
            if !alike.is_empty() {
                let mean = alike.iter().sum::<f64>() / alike.len() as f64;
                played[n].0.figures.insert("order".to_owned(), mean);
            }
        }
        told.push(format!(
            "{}, from minute {} for {minutes} minutes",
            stage.name, stage.minute
        ));
        runs.extend(played.into_iter().map(|(run, _)| run));
    }
    Ok((runs, told))
}
