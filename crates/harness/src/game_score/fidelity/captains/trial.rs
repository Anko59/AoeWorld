use super::{
    BoxError, Kind, Mind, controls,
    ground::{self, CENTRE, ENDS, Field},
    play,
};
use crate::game_score::staging::place::{Mix, shuffled};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, WorldPosition};
use aoe_map::MapChunkGenerator;
use aoe_simulation::{GameWorld, UnitKind};
use gungraun::client_requests::callgrind;
use serde::Serialize;

const SECONDS: u64 = 60;
pub(super) struct Army {
    pub player: PlayerId,
    pub ids: Vec<EntityId>,
    pub leader: EntityId,
    pub mind: Mind,
    goal: TileCoord,
    radius: i32,
    start: Vec<(u16, u32)>,
    funds: u32,
}

fn funds(w: &GameWorld, p: PlayerId) -> u32 {
    w.player_economy(p).map_or(0, |e| {
        let s = e.stockpile;
        s.food + s.wood + s.gold + s.stone
    })
}

pub(super) fn deploy(
    w: &mut GameWorld,
    job: Job,
    side: usize,
    roster: &[UnitKind],
) -> Result<Army, BoxError> {
    let player = PlayerId(side as u16);
    w.stage_expedition(player, 1000);
    let count = if job.kind == Kind::Unequal && side == 1 {
        12
    } else {
        8
    };
    let anchor = ground::anchor(job.kind, side);
    let places = ground::places(w, anchor, count + 1);
    let mut ids = Vec::new();
    let mut start = Vec::new();
    for (&kind, index) in roster[..count]
        .iter()
        .chain([&UnitKind::Captain])
        .zip(shuffled(count + 1, job.seed + side as u64))
    {
        let at = WorldPosition::from_tile_center(places[index])?;
        let id = w.spawn_kind(player, kind, at)?;
        ids.push(id);
        start.push((
            w.unit(id).ok_or("missing soldier")?.hp,
            ground::price(kind).ok_or("unpriced unit")?,
        ));
    }
    let leader = ids[count];
    if ids[..count]
        .iter()
        .any(|&id| w.captain_controller(id) != Some(leader))
    {
        return Err("uncommanded soldier at start".into());
    }
    let army = Army {
        player,
        leader,
        ids,
        start,
        mind: job.minds[side],
        funds: funds(w, player),
        goal: if job.kind == Kind::Transit {
            ENDS[1 - side]
        } else {
            CENTRE
        },
        radius: (count as f64).sqrt().ceil() as i32,
    };
    controls::take_over(w, &army)?;
    Ok(army)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Serialize)]
pub(super) struct Grade {
    pub goal: bool,
    pub held_since: Option<u64>,
    pub t90: Option<u64>,
    pub arrival: f64,
    pub lost: f64,
    pub destroyed: f64,
    pub spent: u32,
    pub officer: bool,
    pub survivors: usize,
}

fn inside(tile: TileCoord, centre: TileCoord, r: i32) -> bool {
    (tile.x - centre.x).pow(2) + (tile.y - centre.y).pow(2) <= r * r
}

pub(super) fn damage(hp: u16, max: u16, price: u32) -> f64 {
    f64::from(max.saturating_sub(hp)) * f64::from(price) / f64::from(max)
}

impl Army {
    fn observe(&self, w: &GameWorld, t: u64, grade: &mut Grade) {
        let near = w
            .units()
            .filter(|u| u.hp > 0 && inside(u.position.tile_floor(), self.goal, self.radius));
        let (mut arrived, mut foes) = (0, 0);
        for u in near {
            if u.player == self.player {
                arrived += usize::from(u.id != self.leader);
            } else {
                foes += 1;
            }
        }
        // The commander holds a separate rear post. Dead soldiers stay in the denominator.
        let men = self.ids.len() - 1;
        grade.arrival = arrived as f64 / men as f64;
        if arrived * 10 >= 9 * men {
            grade.t90.get_or_insert(t);
        }
        grade.goal = foes == 0
            && if self.goal == CENTRE {
                arrived > 0
            } else {
                grade.arrival >= 0.9
            };
        if grade.goal {
            grade.held_since.get_or_insert(t);
        } else {
            grade.held_since = None;
        }
    }

    fn finish(&self, w: &GameWorld, g: &mut Grade) {
        for (&id, &(max, value)) in self.ids.iter().zip(&self.start) {
            let hp = w.unit(id).map_or(0, |u| u.hp);
            g.lost += damage(hp, max, value);
            if id == self.leader {
                g.officer = hp > 0;
            } else {
                g.survivors += usize::from(hp > 0);
            }
        }
        g.spent = self.funds.saturating_sub(funds(w, self.player));
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub(super) struct Job {
    pub kind: Kind,
    pub field: usize,
    pub seed: u64,
    pub minds: [Mind; 2],
    pub swapped: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct ResultRow {
    pub job: Job,
    pub grades: [Grade; 2],
    pub hz: u64,
    pub soldier_ticks: u64,
    pub cpu_ns: u64,
}

pub(super) fn run(
    source: &MapChunkGenerator,
    field: &Field,
    job: Job,
    count: bool,
) -> Result<ResultRow, BoxError> {
    let mut row = ResultRow {
        job,
        grades: Default::default(),
        hz: 0,
        soldier_ticks: 0,
        cpu_ns: 0,
    };
    // Transit uses two independent roads over the same ground, with no possible enemy contact.
    let groups: &[&[usize]] = if job.kind == Kind::Transit {
        &[&[0], &[1]]
    } else {
        &[&[0, 1]]
    };
    for group in groups {
        let w = GameWorld::from_generator_cut(source, field.rect, Seed(job.seed))?;
        fight(w, &field.roster, group, &mut row, count)?;
    }
    if job.kind != Kind::Transit {
        row.grades[0].destroyed = row.grades[1].lost;
        row.grades[1].destroyed = row.grades[0].lost;
    }
    Ok(row)
}

pub(super) fn fight(
    mut w: GameWorld,
    roster: &[UnitKind],
    group: &[usize],
    row: &mut ResultRow,
    count: bool,
) -> Result<(), BoxError> {
    w.set_tick_hz(aoe_server::Config::DEFAULT_SIM_HZ);
    w.set_human_seats(&[PlayerId(2)]);
    let views = play::views(&w, true);
    w.set_human_views(&views);
    let job = row.job;
    let hz = u64::from(w.config().tick_hz);
    row.hz = hz;
    let mut random = Mix::new(job.seed);
    let interrupt = 3 + random.draw() % 6;
    let chosen = random.draw() as usize % 8;
    let diversion = ENDS.map(|end| {
        let choices = ground::places(&w, end, 64);
        choices[12 + random.draw() as usize % (choices.len() - 12)]
    });
    let armies = group
        .iter()
        .map(|&s| deploy(&mut w, job, s, roster))
        .collect::<Result<Vec<_>, _>>()?;
    for second in 0..SECONDS {
        // Count matching windows around departure and contact. Native time covers the whole run.
        let sample = count
            && (matches!(second, 0 | 16)
                || (job.kind == Kind::Ambush && second == 6)
                || (job.kind == Kind::Interruption
                    && (second == interrupt || second == interrupt + 4)));
        if count && second > 16 {
            break;
        }
        let mut living = 0;
        if sample {
            callgrind::start_instrumentation();
        }
        let before = play::cpu()?;
        for army in &armies {
            let begin = if job.kind == Kind::Ambush && army.player == PlayerId(1) {
                6
            } else {
                0
            };
            if second < begin {
                continue;
            }
            let interrupted = job.kind == Kind::Interruption;
            if interrupted && second == interrupt && army.mind != Mind::Still {
                let id = army.ids[chosen];
                if w.unit(id).is_some_and(|u| u.hp > 0) {
                    w.issue_player_formation_move(
                        army.player,
                        &[id],
                        aoe_core::Formation::Line,
                        WorldPosition::from_tile_center(diversion[army.player.0 as usize])?,
                        false,
                        false,
                    )?;
                }
            }
            let manual = (interrupted && (interrupt..interrupt + 4).contains(&second))
                .then_some(army.ids[chosen]);
            let change = second == begin || interrupted && second == interrupt + 4;
            if change || army.mind == Mind::Nearest {
                controls::order(
                    &mut w,
                    army,
                    WorldPosition::from_tile_center(army.goal)?,
                    change,
                    manual,
                )?;
            }
        }
        for tick in 1..=hz {
            if !count || sample {
                living += w
                    .units()
                    .filter(|u| u.hp > 0 && u.kind != UnitKind::Captain)
                    .count() as u64;
            }
            w.set_human_views(&views);
            w.advance();
            if !count {
                for army in &armies {
                    army.observe(
                        &w,
                        second * hz + tick,
                        &mut row.grades[army.player.0 as usize],
                    );
                }
            }
        }
        row.cpu_ns += play::cpu()? - before;
        if sample {
            callgrind::stop_instrumentation();
        }
        row.soldier_ticks += living;
    }
    for army in &armies {
        army.finish(&w, &mut row.grades[army.player.0 as usize]);
    }
    let counters = w.counters();
    if w.held_battle_totals().0 > 0
        || [
            "pass_rider_groups_placed_plain",
            "pass_rider_groups_placed_attack",
        ]
        .iter()
        .any(|key| counters.get(*key).is_some_and(|&n| n > 0))
    {
        return Err("unwatched shortcut during contest".into());
    }
    Ok(())
}
