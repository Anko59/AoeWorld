//! One leg: the clock, the player's orders, and what the army achieved.
use super::{
    BoxError, Player, Who, campaign, controls, deploy,
    goals::{look, over, points, raze},
    ground::{self, Field},
    scene::{Opponent, Scene},
};
use crate::{crash::Crash, draw::Mix};
use aoe_core::{
    DiplomaticStance, EntityId, Formation, GeneralOrder, PlayerId, Seed, TileCoord, TileRect,
    WorldPosition,
};
use aoe_map::MapChunkGenerator;
use aoe_server::civilisations::Civilisations;
use aoe_simulation::{GameWorld, HumanView, UnitKind};
use gungraun::client_requests::callgrind;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) struct Job {
    pub scene: usize,
    pub field: usize,
    pub seed: u64,
    pub minds: [Player; 2],
    /// The minds changed places, or in a scene for one mind the ends did.
    pub swapped: bool,
}

pub(super) struct Army {
    pub player: PlayerId,
    /// None for a side without a Captain.
    pub mind: Option<Who>,
    pub crash: Crash,
    pub leader: Option<EntityId>,
    /// Everybody who ever belonged to it: full health and price.
    pub men: BTreeMap<EntityId, (u16, u32)>,
    pub lost_buildings: Vec<(EntityId, u16)>,
    pub goal: TileCoord,
    pub orders: Vec<(u64, TileCoord)>,
    /// Where the player sends the one borrowed soldier.
    pub aside: TileCoord,
    pub towns: Vec<(EntityId, TileRect)>,
    /// Towns of others that fell with its men beside them.
    pub razed: BTreeSet<EntityId>,
    /// Towns of others it took. What it took may burn down later for want of repair.
    pub taken: BTreeSet<EntityId>,
    /// What one of its armies started with.
    pub roster: Vec<UnitKind>,
    /// Boats of a landing, each with its beach.
    pub boats: Vec<(EntityId, TileCoord)>,
    /// The order the General has, and the second it was due.
    pub sent: Option<(u64, GeneralOrder)>,
    /// Realms whose town its men have seen.
    pub found: BTreeSet<PlayerId>,
    /// The General is new and has no Captains yet.
    pub successor: bool,
    pub funds: u32,
    /// Soldiers at the start.
    pub started: usize,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Grade {
    pub goal: bool,
    /// Tick since which the goal is reached without a break.
    pub held: Option<u64>,
    /// How near the goal is, 0 to 1.
    pub progress: f64,
    /// Shares of the own army's price and of the enemies'.
    pub lost: f64,
    pub destroyed: f64,
    pub spent: f64,
    pub leader: bool,
    /// 0 to 100 (docs/scale/captains.md).
    pub points: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Row {
    pub job: Job,
    pub grades: [Grade; 2],
    /// Whose mind panicked, which ended the game.
    pub crashed: [bool; 2],
    pub leaders: [Option<u16>; 2],
    pub soldier_ticks: u64,
    pub milliseconds: f64,
}

pub(super) fn funds(w: &GameWorld, p: PlayerId) -> u32 {
    w.player_economy(p).map_or(0, |e| {
        let s = e.stockpile;
        s.food + s.wood + s.gold + s.stone
    })
}

pub(super) fn view(w: &GameWorld) -> HumanView {
    let config = w.config();
    HumanView {
        player: HumanView::SEES_ALL,
        region: TileRect::from_xywh(0, 0, config.width_tiles, config.height_tiles),
        unit_zoom: true,
    }
}

impl Army {
    /// Recruits belong to the army from the second they stand on the map.
    pub(super) fn join(&mut self, w: &GameWorld) {
        let rules = w.civilisation_rules(self.player);
        let own = w.units().filter(|u| u.player == self.player);
        // A boat that has landed its men is no part of the army, nor is who repairs a town.
        let fights = |kind| !matches!(kind, UnitKind::TransportShip | UnitKind::Villager);
        for u in own.filter(|u| fights(u.kind)) {
            self.men
                .entry(u.id)
                .or_insert_with(|| (u.max_hp, ground::price(rules, u.kind).unwrap_or(100)));
        }
    }

    pub(super) fn fights_on(&self, w: &GameWorld) -> bool {
        self.soldiers().any(|id| {
            w.unit(id)
                .is_some_and(|u| u.hp > 0 && u.player == self.player)
        })
    }

    pub(super) fn soldiers(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.men
            .keys()
            .copied()
            .filter(|&id| Some(id) != self.leader)
    }

    /// Price of the army, and of the health it has lost.
    pub(super) fn losses(&self, w: &GameWorld) -> (f64, f64) {
        self.men
            .iter()
            .fold((0., 0.), |(all, lost), (&id, &(max, price))| {
                // Who went over to another realm is lost as well.
                let own = w.unit(id).filter(|u| u.player == self.player);
                let hp = own.map_or(0, |u| u.hp).min(max);
                let price = f64::from(price);
                (
                    all + price,
                    lost + price * f64::from(max - hp) / f64::from(max.max(1)),
                )
            })
    }

    pub(super) fn unharmed(&self, w: &GameWorld) -> bool {
        self.losses(w).1 == 0.
            && self
                .lost_buildings
                .iter()
                .all(|&(id, hp)| w.building(id).is_some_and(|b| b.hp >= hp))
    }

    /// Health left in each of its first towns while `held` says so of the owner, 0 to 1.
    pub(super) fn stand<'a>(
        &'a self,
        w: &'a GameWorld,
        held: impl Fn(PlayerId) -> bool + 'a,
    ) -> impl Iterator<Item = f64> + 'a {
        self.towns.iter().map(move |&(id, _)| {
            w.building(id)
                .filter(|b| held(b.player))
                .map_or(0., |b| f64::from(b.hp) / f64::from(b.max_hp.max(1)))
        })
    }
}

pub(super) fn run(
    source: &MapChunkGenerator,
    field: &Field,
    scene: &Scene,
    job: Job,
    civilisations: Option<&Civilisations>,
    count: bool,
) -> Result<Row, BoxError> {
    let cut = GameWorld::from_generator_cut(source, field.rect, Seed(job.seed))?;
    play(cut, field, scene, job, civilisations, count)
}

pub(super) fn play(
    w: GameWorld,
    field: &Field,
    scene: &Scene,
    job: Job,
    civilisations: Option<&Civilisations>,
    count: bool,
) -> Result<Row, BoxError> {
    watch(
        w,
        field,
        scene,
        job,
        civilisations,
        count,
        &mut |_, _, _| {},
    )
}

/// `play`, with `look_on` before each second and at the end.
pub(super) fn watch(
    mut w: GameWorld,
    field: &Field,
    scene: &Scene,
    job: Job,
    civilisations: Option<&Civilisations>,
    count: bool,
    look_on: &mut dyn FnMut(u64, &GameWorld, &[Army]),
) -> Result<Row, BoxError> {
    let mut armies = deploy::armies(&mut w, field, scene, job, civilisations)?;
    let views = [view(&w)];
    let hz = u64::from(w.config().tick_hz);
    let mut random = Mix::new(job.seed);
    let borrowed = 3 + random.draw() % 6;
    let chosen = random.below(5);
    let leaders = [0, 1].map(|p| w.civilisation_id(PlayerId(p)));
    let mut row = Row {
        job,
        grades: Default::default(),
        crashed: [false; 2],
        leaders,
        soldier_ticks: 0,
        milliseconds: 0.,
    };
    let mut last = 0;
    for second in 0..scene.seconds {
        let event = scene.sides.iter().any(|side| {
            side.orders.iter().any(|order| order.0 == second)
                || side.borrowed && (second == borrowed || second == borrowed + 4)
        });
        // The first order makes the game read its land, which would hide all else.
        let sample = count && second > 0 && (event || second == 8 || second == 16);
        if count && second > 16 {
            break;
        }
        look_on(second, &w, &armies);
        let began = Instant::now();
        if sample {
            callgrind::start_instrumentation();
        }
        let rivals = campaign::rivals(&w, &armies);
        for (army, side) in armies.iter_mut().zip(&scene.sides) {
            army.join(&w);
            let led = side.captains > 0 && army.mind.is_some();
            let man = army.soldiers().nth(chosen).filter(|_| side.borrowed);
            if side.captains == 0
                && let (Some(leader), Some(Who::Idle | Who::Candidate(_))) =
                    (army.leader, army.mind)
            {
                w.stage_unaided_march(leader);
            }
            if side.falls == Some(second)
                && let Some(leader) = army.leader
                && w.unit(leader).is_some_and(|u| u.hp > 0)
            {
                w.issue_delete(army.player, &[leader])?;
            }
            if second == borrowed
                && let Some(man) = man
                && w.unit(man).is_some_and(|u| u.hp > 0)
            {
                let to = WorldPosition::from_tile_center(army.aside)?;
                // Where the mind has led him by now, he may find no way. Then he stays.
                let _ = w.issue_player_formation_move(
                    army.player,
                    &[man],
                    Formation::Line,
                    to,
                    false,
                    false,
                );
            }
            let order = army
                .orders
                .iter()
                .rev()
                .find(|order| order.0 <= second)
                .copied();
            if let Some((at, to)) = order
                && at == second
                && !led
            {
                controls::send(&mut w, army, to, second)?;
            }
            // A neutral realm minds its own land.
            if army.mind.is_none() && !side.neutral {
                controls::plain(&mut w, army, order.map(|order| order.1))?;
                if side.train && second % 5 == 0 {
                    controls::recruit(&mut w, army, second);
                }
            }
            if led {
                match campaign::lead(&mut w, army, side, second, &rivals) {
                    // The land is at fault, not the mind.
                    Err(error) if second <= campaign::LANDING => return Err(error),
                    // An order may not reach a General where his mind has led him. The player
                    // repeats it each second.
                    _ => {}
                }
            }
        }
        for tick in 1..=hz {
            if !count || sample {
                row.soldier_ticks += w
                    .units()
                    .filter(|u| u.hp > 0 && u.kind != UnitKind::Captain)
                    .count() as u64;
            }
            w.set_human_views(&views);
            w.advance();
            last = second * hz + tick;
            row.crashed = [0, 1].map(|i| armies.get(i).is_some_and(|a| a.crash.happened()));
            let crashed = row.crashed.contains(&true);
            if !crashed && (count || tick % (hz / 2).max(1) != 0) {
                continue;
            }
            if armies.len() > 2 {
                raze(&w, &mut armies);
            }
            for (role, side) in scene.sides.iter().enumerate().take(2) {
                let (progress, goal) = look(&w, side.goal, &armies, role);
                let grade = &mut row.grades[role];
                (grade.progress, grade.goal) = (progress, goal);
                grade.held = goal.then(|| grade.held.unwrap_or(second * hz + tick));
            }
            if crashed {
                break;
            }
        }
        if sample {
            callgrind::stop_instrumentation();
        }
        row.milliseconds += began.elapsed().as_secs_f64() * 1000.;
        if row.crashed.contains(&true) || over(&w, scene, &armies, &row.grades) {
            break;
        }
    }
    look_on(last.div_ceil(hz), &w, &armies);
    for army in &mut armies {
        army.join(&w);
    }
    let sums: Vec<_> = armies.iter().map(|army| army.losses(&w)).collect();
    for (role, side) in scene.sides.iter().enumerate().take(2) {
        let army = &armies[role];
        let foes = armies.iter().zip(&sums).filter(|(other, _)| {
            w.diplomatic_stance(army.player, other.player) == DiplomaticStance::Enemy
        });
        let (all, lost) = foes.fold((0., 0.), |(a, l), (_, s)| (a + s.0, l + s.1));
        let share = |(all, lost): (f64, f64)| if all > 0. { lost / all } else { 0. };
        let grade = &mut row.grades[role];
        grade.lost = share(sums[role]);
        grade.destroyed = share((all, lost));
        let left = funds(&w, army.player);
        grade.spent = f64::from(army.funds.saturating_sub(left)) / f64::from(army.funds.max(1));
        grade.leader = army
            .leader
            .is_some_and(|id| w.unit(id).is_some_and(|u| u.hp > 0));
        // Who is left alone in a duel has won it, also when nobody had met yet.
        if scene.duel() && row.crashed[1 - role] {
            (grade.goal, grade.held) = (true, grade.held.or(Some(last)));
        }
        grade.points = points(side.goal, grade, scene.seconds * hz);
        if row.crashed[role] {
            (grade.goal, grade.held, grade.points) = (false, None, 0.);
        }
    }
    watched(&w)?;
    Ok(row)
}

fn watched(w: &GameWorld) -> Result<(), BoxError> {
    let counters = w.counters();
    let skipped = [
        "pass_rider_groups_placed_plain",
        "pass_rider_groups_placed_attack",
    ]
    .iter()
    .any(|key| counters.get(*key).is_some_and(|&n| n > 0));
    if skipped || w.held_battle_totals().0 > 0 {
        return Err("unwatched shortcut during contest".into());
    }
    Ok(())
}

/// Seeds for each piece of land, used or not.
const DRAWS: u64 = 3;

/// Every leg of one scene on one field: minds against today's and each other, from both sides.
/// Where no mind opposes them, each mind plays alone from both ends.
pub(super) fn jobs(
    scene: usize,
    which: &Scene,
    field: usize,
    draw: u64,
    minds: &[Who],
) -> Vec<Job> {
    let seed = field as u64 * DRAWS + draw;
    let other = match which.opponent {
        Some(Opponent::Orders) => Player::Orders,
        _ => Player::Nobody,
    };
    let mut pairs = Vec::new();
    for (i, &a) in minds.iter().enumerate() {
        if !which.duel() {
            pairs.push([Player::Mind(a), other]);
            continue;
        }
        for &b in &minds[i..] {
            // Idle is only there to lose to today's mind.
            if a == Who::Today || a != b && b != Who::Idle && a != Who::Idle {
                pairs.push([Player::Mind(a), Player::Mind(b)]);
            }
        }
    }
    let both = |minds: [Player; 2]| {
        [false, true].map(|swapped| Job {
            scene,
            field,
            seed,
            minds: if swapped && which.duel() {
                [minds[1], minds[0]]
            } else {
                minds
            },
            swapped,
        })
    };
    pairs
        .into_iter()
        .flat_map(both)
        // The same mind on both sides is the same leg twice.
        .filter(|job| !job.swapped || job.minds[0] != job.minds[1])
        .collect()
}
