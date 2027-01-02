//! One leg: the clock, the player's orders, and what the army achieved.
use super::{
    BoxError, Player, Who, controls, deploy,
    ground::{self, Field},
    scene::{Goal, Opponent, Scene, Side},
};
use crate::draw::Mix;
use aoe_core::{
    DiplomaticStance, EntityId, Formation, PlayerId, Seed, TileCoord, TileRect, WorldPosition,
};
use aoe_map::MapChunkGenerator;
use aoe_server::civilisations::Civilisations;
use aoe_simulation::{GameWorld, HumanView, UnitKind};
use gungraun::client_requests::callgrind;
use serde::Serialize;
use std::{collections::BTreeMap, time::Instant};

#[derive(Clone, Copy, Debug, Serialize)]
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
    pub leader: Option<EntityId>,
    /// Everybody who ever belonged to it: full health and price.
    pub men: BTreeMap<EntityId, (u16, u32)>,
    pub lost_buildings: Vec<(EntityId, u16)>,
    pub goal: TileCoord,
    pub orders: Vec<(u64, TileCoord)>,
    /// Where the player sends the one borrowed soldier.
    pub aside: TileCoord,
    pub town: Option<EntityId>,
    pub funds: u32,
    /// Soldiers at the start.
    pub started: usize,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Serialize)]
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

#[derive(Debug, Serialize)]
pub(super) struct Row {
    pub job: Job,
    pub grades: [Grade; 2],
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
        for u in w.units().filter(|u| u.player == self.player) {
            self.men
                .entry(u.id)
                .or_insert_with(|| (u.max_hp, ground::price(rules, u.kind).unwrap_or(100)));
        }
    }

    pub(super) fn soldiers(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.men
            .keys()
            .copied()
            .filter(|&id| Some(id) != self.leader)
    }

    /// Price of the army, and of the health it has lost.
    fn losses(&self, w: &GameWorld) -> (f64, f64) {
        self.men
            .iter()
            .fold((0., 0.), |(all, lost), (&id, &(max, price))| {
                let hp = w.unit(id).map_or(0, |u| u.hp).min(max);
                let price = f64::from(price);
                (
                    all + price,
                    lost + price * f64::from(max - hp) / f64::from(max.max(1)),
                )
            })
    }

    fn unharmed(&self, w: &GameWorld) -> bool {
        self.losses(w).1 == 0.
            && self
                .lost_buildings
                .iter()
                .all(|&(id, hp)| w.building(id).is_some_and(|b| b.hp >= hp))
    }

    /// Health left in a town that is still its realm's, 0 to 1.
    fn town_stands(&self, w: &GameWorld) -> f64 {
        let town = self.town.and_then(|id| w.building(id));
        town.filter(|b| b.player == self.player)
            .map_or(0., |b| f64::from(b.hp) / f64::from(b.max_hp.max(1)))
    }
}

/// How near `goal` the army is, and whether it is reached.
fn look(w: &GameWorld, goal: Goal, armies: &[Army], role: usize) -> (f64, bool) {
    let army = &armies[role];
    let men = army.soldiers().count().max(1);
    let reach = ((men as f64).sqrt().ceil() as i32 + 1).max(5);
    let near = |tile: TileCoord| {
        (tile.x - army.goal.x).pow(2) + (tile.y - army.goal.y).pow(2) <= reach * reach
    };
    // The player's order takes the Captain there even when his mind does nothing. Only men count.
    let (mut there, mut foes) = (0, 0);
    for u in w
        .units()
        .filter(|u| u.hp > 0 && near(u.position.tile_floor()))
    {
        if u.player == army.player {
            there += usize::from(Some(u.id) != army.leader);
        } else if w.diplomatic_stance(army.player, u.player) == DiplomaticStance::Enemy {
            foes += 1;
        }
    }
    let share = (there as f64 / army.started.max(1) as f64).min(1.);
    match goal {
        Goal::Hold => (share, foes == 0 && there > 0),
        Goal::Arrive => {
            let peace = armies.iter().all(|other| {
                w.diplomatic_stance(army.player, other.player) != DiplomaticStance::Neutral
                    || other.unharmed(w)
            });
            (share, share >= 0.9 && foes == 0 && peace)
        }
        Goal::Take => {
            let towns = armies
                .iter()
                .filter(|a| a.player != army.player && a.town.is_some());
            let stands = towns.map(|a| a.town_stands(w)).fold(0., f64::max);
            let alive = army
                .soldiers()
                .any(|id| w.unit(id).is_some_and(|u| u.hp > 0));
            (1. - stands, stands == 0. && alive)
        }
        Goal::Keep => {
            let stands = army.town_stands(w);
            (stands, stands > 0.)
        }
    }
}

pub(super) fn points(goal: Goal, g: &Grade, ticks: u64) -> f64 {
    // To fight well is to lose the smaller share. On a march, to arrive whole.
    let fight = if goal == Goal::Arrive {
        if g.progress >= 0.5 { 1. - g.lost } else { 0. }
    } else if g.destroyed > 0. {
        g.destroyed / (g.destroyed + g.lost)
    } else {
        0.
    };
    let won = match (g.goal, g.held) {
        // Time is no merit in keeping what one has.
        (true, Some(at)) if goal != Goal::Keep => {
            50. + 5. * (1. - at as f64 / ticks as f64) + 5. * (1. - g.spent)
        }
        (true, _) => 50. + 10. * (1. - g.spent),
        _ => 0.,
    };
    won + 20. * g.progress + 20. * fight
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
    mut w: GameWorld,
    field: &Field,
    scene: &Scene,
    job: Job,
    civilisations: Option<&Civilisations>,
    count: bool,
) -> Result<Row, BoxError> {
    let mut armies = deploy::armies(&mut w, field, scene, job, civilisations)?;
    let views = [view(&w)];
    let towns = armies.iter().filter(|army| army.town.is_some());
    let rivals: Vec<_> = towns.map(|army| army.player).collect();
    let hz = u64::from(w.config().tick_hz);
    let mut random = Mix::new(job.seed);
    let borrowed = 3 + random.draw() % 6;
    let chosen = random.below(5);
    let leaders = [0, 1].map(|p| w.civilisation_id(PlayerId(p)));
    let mut row = Row {
        job,
        grades: Default::default(),
        leaders,
        soldier_ticks: 0,
        milliseconds: 0.,
    };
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
        let began = Instant::now();
        if sample {
            callgrind::start_instrumentation();
        }
        for (army, side) in armies.iter_mut().zip(&scene.sides) {
            army.join(&w);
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
                w.issue_player_formation_move(
                    army.player,
                    &[man],
                    Formation::Line,
                    to,
                    false,
                    false,
                )?;
            }
            let order = army
                .orders
                .iter()
                .rev()
                .find(|order| order.0 <= second)
                .copied();
            if let Some((at, to)) = order
                && at == second
            {
                if side.captains > 0 && army.mind.is_some() {
                    controls::campaign(&mut w, army, side.goal, to, &rivals)?;
                } else {
                    controls::send(&mut w, army, to)?;
                }
            }
            // A neutral realm minds its own land.
            if army.mind.is_none() && !side.neutral {
                controls::plain(&mut w, army, order.map(|order| order.1))?;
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
            if count || tick % (hz / 2).max(1) != 0 {
                continue;
            }
            for (role, side) in scene.sides.iter().enumerate().take(2) {
                let (progress, goal) = look(&w, side.goal, &armies, role);
                let grade = &mut row.grades[role];
                (grade.progress, grade.goal) = (progress, goal);
                grade.held = goal.then(|| grade.held.unwrap_or(second * hz + tick));
            }
        }
        if sample {
            callgrind::stop_instrumentation();
        }
        row.milliseconds += began.elapsed().as_secs_f64() * 1000.;
        // A General who has every rival's town has ended the campaign.
        let won = |(side, grade): (&Side, &Grade)| {
            side.captains > 0 && side.goal == Goal::Take && grade.goal
        };
        if scene.sides.iter().zip(&row.grades).any(won) {
            break;
        }
    }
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
        grade.points = points(side.goal, grade, scene.seconds * hz);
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
