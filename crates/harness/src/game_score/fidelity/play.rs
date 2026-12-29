//! One run: a moment put back on a freshly loaded map, watched or not, ticked to its end on one
//! thread, whose instructions and time are counted. No computer player thinks meanwhile: the
//! units follow the orders they had, their Generals and Stewards go on leading.
use super::super::BoxError;
use super::moments::Moment;
use super::scenarios::SCENARIOS;
use super::scene::{Figures, Scene};
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_server::{HeadlessMatch, replay::ThreadInstructions};
use aoe_simulation::{GameWorld, HumanView, WorldSnapshot};
use std::{borrow::Cow, path::Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Job {
    /// Its number in `SCENARIOS`.
    pub scenario: usize,
    /// Its number among the scenario's moments.
    pub moment: usize,
    pub nudge: u64,
    /// All the time; else never, or every other minute where the scenario says so.
    pub watched: bool,
}

impl Job {
    /// Whether the person looks in this second.
    pub fn looks(self, second: u64) -> bool {
        self.watched || SCENARIOS[self.scenario].glances && (second / GLANCE).is_multiple_of(2)
    }
}

/// Seconds a person who looks now and then looks, and then looks away.
const GLANCE: u64 = 60;

/// Where everybody stands at the end: tiles from the corner of the place, and whose they are.
pub(super) type Ends = Vec<(i32, i32, &'static str)>;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub(super) struct Run {
    pub scenario: usize,
    pub moment: usize,
    pub nudge: u64,
    pub watched: bool,
    pub figures: Figures,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub realm_names: std::collections::BTreeMap<PlayerId, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub provinces: Vec<aoe_map::ProvinceLabel>,
    pub ticks: u64,
    /// At the start.
    pub units: u64,
    /// Units alive, added up over the ticks.
    pub unit_ticks: u64,
    /// Of the ticks alone; `None` where the machine has no counter.
    pub instructions: Option<u64>,
    pub cpu_ns: u64,
    /// Fights held as one battle and groups set along their route: none in a watched run.
    pub shortcuts: u64,
    #[serde(skip)]
    pub ends: Ends,
    #[serde(skip)]
    pub ground: String,
}

/// The map as a match loads it, with nobody on it.
pub(super) fn bare(
    directory: &Path,
    hash: &str,
    cut: Option<aoe_core::TileRect>,
) -> Result<GameWorld, BoxError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    Ok(runtime.block_on(HeadlessMatch::bare_region(directory, hash, cut))?)
}

/// Lays `start` on the bare `world`, which is the `map` of that hash.
pub(super) fn lay(
    world: &mut GameWorld,
    map: &str,
    start: Cow<'_, WorldSnapshot>,
) -> Result<(), BoxError> {
    let hash = *blake3::Hash::from_hex(map)?.as_bytes();
    world.restore_snapshot_with_probe(start, hash, &|| false, &mut |_| {})?;
    Ok(())
}

/// Processor time of this thread.
pub(super) fn cpu() -> Result<u64, BoxError> {
    let time = nix::time::clock_gettime(nix::time::ClockId::CLOCK_THREAD_CPUTIME_ID)?;
    Ok(time.tv_sec() as u64 * 1_000_000_000 + time.tv_nsec() as u64)
}

/// What the person looks at: the whole map, single units drawn, or nothing.
pub(super) fn views(world: &GameWorld, looks: bool) -> Vec<HumanView> {
    let config = world.config();
    let everything = TileRect::new(
        TileCoord::new(0, 0),
        TileCoord::new(config.width_tiles, config.height_tiles),
    );
    let view = HumanView {
        player: HumanView::SEES_ALL,
        region: everything,
        unit_zoom: true,
    };
    if looks { vec![view] } else { Vec::new() }
}

/// The person who looks, or does not: a seat above everybody's. One that owned an army would have
/// that army played in full, watched or not.
pub(super) fn onlooker(start: &WorldSnapshot) -> PlayerId {
    let seats = start.players.iter().map(|player| player.player.0);
    let units = start.units.iter().map(|unit| unit.unit.player.0);
    let last = seats.chain(units).max();
    PlayerId(last.map_or(0, |last| last + 1))
}

/// Plays `moment` on the bare `world`, on the calling thread alone: call it on a pool of one.
pub(super) fn play(mut world: GameWorld, moment: &Moment, job: Job) -> Result<Run, BoxError> {
    let mut start = moment.nudged(job.nudge);
    let mixed = SCENARIOS[job.scenario].kind == super::scenarios::Kind::Mixed;
    if mixed {
        super::encounters::wound(&mut start, &moment.cast);
    }
    let mut raid = (SCENARIOS[job.scenario].kind == super::scenarios::Kind::Alarm)
        .then(|| super::encounters::raid::Raid::prepare(&mut start, moment))
        .transpose()?;
    world.set_human_seats(&[onlooker(&start)]);
    let views = [false, true].map(|looks| views(&world, looks));
    world.set_human_views(&views[usize::from(job.looks(0))]);
    lay(&mut world, &moment.map, Cow::Owned(start))?;
    world.start_match_statistics(None);
    let mut contact = mixed
        .then(|| super::encounters::Contact::begin(&mut world, moment))
        .transpose()?;
    let mut relief = (SCENARIOS[job.scenario].kind == super::scenarios::Kind::Relief)
        .then(|| super::encounters::relief::Relief::begin(&mut world, moment))
        .transpose()?;
    let mut frontier = (SCENARIOS[job.scenario].kind == super::scenarios::Kind::Frontier)
        .then(|| super::encounters::crowns::Frontier::begin(&mut world, moment))
        .transpose()?;
    let mut field =
        super::encounters::field::Field::begin(&mut world, moment, SCENARIOS[job.scenario].kind)?;
    let mut scene = Scene::new(&mut world, moment)?;
    if let Some(alarm) = &raid {
        world.deploy_view(moment.place);
        alarm.begin(&mut world);
    }
    scene.orders(&mut world);
    let hz = u64::from(world.config().tick_hz);
    let mut run = Run {
        scenario: job.scenario,
        moment: job.moment,
        nudge: job.nudge,
        watched: job.watched,
        units: world.units().count() as u64,
        ..Run::default()
    };
    let mut counter = ThreadInstructions::open();
    let mut counted = counter.is_some().then_some(0);
    loop {
        let units = world.units().count() as u64;
        let views = &views[usize::from(job.looks(run.ticks / hz))];
        let from = (counter.as_mut().and_then(ThreadInstructions::read), cpu()?);
        for _ in 0..hz {
            world.set_human_views(views);
            world.advance();
        }
        let to = (counter.as_mut().and_then(ThreadInstructions::read), cpu()?);
        run.ticks += hz;
        run.unit_ticks += units * hz;
        run.cpu_ns += to.1 - from.1;
        counted = match (counted, from.0, to.0) {
            (Some(sum), Some(from), Some(to)) => Some(sum + to - from),
            _ => None,
        };
        if let Some(field) = &mut field {
            field.observe(&world, run.ticks / hz);
        }
        if let Some(contact) = &mut contact {
            contact.observe(&world);
        }
        if let Some(alarm) = &mut raid {
            alarm.observe(&mut world, run.ticks / hz);
        }
        if let Some(column) = &mut relief {
            column.observe(&mut world, run.ticks / hz);
        }
        if let Some(border) = &mut frontier {
            border.observe(&mut world, run.ticks / hz);
        }
        if scene.look(&world, run.ticks / hz) {
            break;
        }
        scene.orders(&mut world);
    }
    run.instructions = counted;
    let counters = world.counters();
    run.shortcuts = world.held_battle_totals().0
        + [
            "pass_rider_groups_placed_plain",
            "pass_rider_groups_placed_attack",
        ]
        .iter()
        .filter_map(|name| counters.get(*name))
        .sum::<u64>();
    run.ends = scene.ends(&world);
    if moment.public && job.watched && job.nudge == 0 {
        run.ground = ground(&world, moment.place);
    }
    run.figures = scene.figures(&mut world);
    if let Some(field) = field {
        field.finish(&world, &mut run.figures);
    }
    if let Some(contact) = contact {
        contact.finish(&mut world, &mut run.figures);
    }
    if let Some(alarm) = raid {
        alarm.finish(&world, &mut run.figures);
    }
    if let Some(column) = relief {
        column.finish(&mut world, &mut run.figures);
    }
    if let Some(border) = frontier {
        border.finish(&mut world, &mut run.figures);
    }
    Ok(run)
}

/// Sample the centre of each public display cell, in the same row-major
/// order as the page's density grid. No map coordinates leave this process.
fn ground(world: &GameWorld, place: TileRect) -> String {
    use aoe_map::{GroundMaterial as G, WaterKind};
    let (w, h) = (place.width(), place.height());
    let edge = w.max(h).max(1);
    let cells = |n: i32| (24 * n + edge - 1) / edge;
    let (cols, rows) = (cells(w), cells(h));
    let mut out = String::new();
    for row in 0..rows {
        for col in 0..cols {
            let at = TileCoord::new(
                place.min.x + (2 * col + 1) * w / (2 * cols),
                place.min.y + (2 * row + 1) * h / (2 * rows),
            );
            let tile = match world.terrain() {
                aoe_simulation::Terrain::Map { generator, .. } => generator.tile_at(at),
                aoe_simulation::Terrain::Uniform(_) => None,
            };
            out.push(match tile {
                Some(t) if t.water != WaterKind::None => 'w',
                Some(t) => match t.material {
                    G::ForestFloor => 'f',
                    G::Sand => 's',
                    G::Rock | G::Gravel => 'r',
                    _ => 'g',
                },
                None => 'g',
            });
        }
    }
    out
}
