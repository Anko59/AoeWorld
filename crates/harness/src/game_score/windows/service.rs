//! What the game did in a window of ticks, in whole numbers: the same match
//! gives the same ones at any worker count, so two runs can be compared
//! exactly. (Wall time and memory are in `cost`.)
use super::size::Size;
use crate::game_score::counters::{
    Delay, Events, GeneralTotals, ISSUERS, IssuerTotals, OrderCounts, RouteTotals, Sample,
    StewardTotals, TickRow,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod battle;
mod fights;
mod group_activity;
use group_activity::{issuer_between, routes_between};
mod quantiles;
pub(in crate::game_score) use self::{battle::Battle, fights::Fights, quantiles::Quantiles};

/// Everything a run recorded, to read windows from.
#[derive(Clone, Copy)]
pub(in crate::game_score) struct Record<'a> {
    /// `rows[n - 1]` is tick `n`.
    pub rows: &'a [TickRow],
    pub samples: &'a [Sample],
    pub events: &'a Events,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Arrival {
    /// Movement orders of every kind seen starting in the window.
    pub orders_given: u64,
    /// Orders that begin eight tiles or more from their goal, without a target
    /// to attack: the only ones that say how well units get where they are sent.
    pub marches: OrderCounts,
    /// Orders that begin closer.
    pub short_orders: OrderCounts,
    /// Orders towards a target to attack: they end where the weapon reaches.
    pub chases: OrderCounts,
    /// Marches arrived in parts per thousand of the marches that ended.
    pub marches_arrived_permille: Option<u64>,
    /// From a march showing to its arrival.
    pub march_ticks: Quantiles,
    /// From the order showing to the unit stepping (its position changing).
    pub order_to_first_step_ticks: Quantiles,
}

impl Arrival {
    /// Every order that got within two tiles of its goal, whatever its kind.
    pub fn arrived(&self) -> u64 {
        self.marches.arrived + self.short_orders.arrived + self.chases.arrived
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Planning {
    pub route_orders: u64,
    pub route_searches: u64,
    pub solved_when_given: u64,
    pub cache_hits: u64,
    pub stuck: u64,
    pub expired: u64,
    pub approached: u64,
    /// Movers waiting for a route, at the end and the most at a sample.
    pub waiting_end: u64,
    pub waiting_peak: u64,
    /// The 95th percentile of their wait so far (ticks), at the end and the
    /// worst at a sample; and the longest single wait at a sample.
    pub wait_p95_ticks_end: u64,
    pub wait_p95_ticks_peak: u64,
    pub oldest_wait_ticks_peak: u64,
    /// Route searches that ended without a route, and the search nodes they spent: wasted route
    /// work, in all and by the kind of unit that asked.
    pub failed_searches: u64,
    pub failed_search_work: u64,
    pub failed_search_work_by_kind: ByKind,
    /// The call sites and failure reasons (`file:line reason`) whose failed routes spent the
    /// most search work in the window (at most `CALLERS`), to name who asks for what and why.
    #[serde(default)]
    pub failed_search_work_by_caller: BTreeMap<String, u64>,
    /// The latest searches that failed after 16 Ki work or more: what the costly ones looked for.
    #[serde(default)]
    pub failed_route_samples: Vec<String>,
}

/// How many call sites `Planning::failed_search_work_by_caller` keeps.
const CALLERS: usize = 8;

/// The `CALLERS` call sites whose failed work grew most from `first` to `last`.
fn top_callers(
    first: &BTreeMap<String, u64>,
    last: &BTreeMap<String, u64>,
) -> BTreeMap<String, u64> {
    let mut grown: Vec<(&String, u64)> = last
        .iter()
        .map(|(at, &work)| (at, work.saturating_sub(first.get(at).copied().unwrap_or(0))))
        .filter(|&(_, work)| work > 0)
        .collect();
    grown.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    grown
        .into_iter()
        .take(CALLERS)
        .map(|(at, work)| (at.clone(), work))
        .collect()
}

/// One number for each kind of unit that asks for routes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct ByKind {
    pub villager: u64,
    pub soldier: u64,
    pub siege: u64,
    pub ship: u64,
}

impl From<[u64; 4]> for ByKind {
    fn from([villager, soldier, siege, ship]: [u64; 4]) -> Self {
        Self {
            villager,
            soldier,
            siege,
            ship,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Management {
    /// The Steward's and the General's work, summed over the ticks.
    pub steward: StewardTotals,
    pub general: GeneralTotals,
    /// Orders by who issued them (the Vassal keeps no per-tick work counter:
    /// its orders are its work).
    pub orders_by_issuer: BTreeMap<String, IssuerTotals>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Delivered {
    pub food: u64,
    pub wood: u64,
    pub gold: u64,
    pub stone: u64,
}

impl Delivered {
    pub fn total(&self) -> u64 {
        self.food + self.wood + self.gold + self.stone
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Economy {
    pub delivered: Delivered,
    pub delivered_total: u64,
    /// Ticks where the reading of the engine's delivery window contradicted
    /// itself: always 0 unless the bookkeeping of `income` is wrong.
    pub income_faults: u64,
}

/// What happened at the choke of a staged scenario (`march`, `battle`): the crossing of the line
/// drawn across the neck. Ticks are those of the run, not of the window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Crossing {
    /// Units staged, from the first tick.
    pub units_sent: u64,
    /// Units that crossed the line for the first time in the window, and the most that did in any
    /// one game minute (600 ticks) of it: what the neck lets through.
    pub crossed: u64,
    pub crossed_per_minute_peak: u64,
    pub first_crossing_tick: Option<u64>,
    pub last_crossing_tick: Option<u64>,
    /// Units alive at the end of the window that have not crossed.
    pub waiting_near_side: u64,
    /// The longest a unit stood still inside the neck, in the window (ticks).
    pub standing_still_inside_ticks: u64,
    /// Units alive within two tiles of the last goal they were given, at the end of the window,
    /// and whether that is every unit sent.
    pub arrived_at_goal: u64,
    pub all_arrived: bool,
}

/// What crossed the necks of the map in a game played from a stage (#1109, step 6): a line across
/// every neck the survey keeps, a unit counted once per neck. Where armies queue to cross a river.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Necks {
    pub watched: u64,
    /// Crossings of a neck line in the window, and the most in any one game minute of it.
    pub crossed: u64,
    pub crossed_per_minute_peak: u64,
    /// The longest a unit stood still inside a neck, in the window (ticks).
    pub standing_still_inside_ticks: u64,
}

/// The most of `value` over the rows of any one game minute: a sliding sum over the ticks.
fn minute_peak(rows: &[TickRow], value: fn(&TickRow) -> u64) -> u64 {
    let minute = super::TICKS_PER_MINUTE as usize;
    let (mut inside, mut peak) = (0_u64, 0_u64);
    for (index, row) in rows.iter().enumerate() {
        inside += value(row);
        if let Some(gone) = index.checked_sub(minute).and_then(|old| rows.get(old)) {
            inside -= value(gone);
        }
        peak = peak.max(inside);
    }
    peak
}

/// The neck numbers of `rows`, for a run watched at the necks of its map.
fn neck_numbers(rows: &[TickRow], last: &Sample) -> Option<Necks> {
    Some(Necks {
        watched: last.necks_watched?,
        crossed: rows.iter().map(|row| row.neck_crossed).sum(),
        crossed_per_minute_peak: minute_peak(rows, |row| row.neck_crossed),
        standing_still_inside_ticks: rows
            .iter()
            .map(|row| row.neck_still_peak)
            .max()
            .unwrap_or(0),
    })
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Service {
    pub size: Size,
    pub arrival: Arrival,
    pub planning: Planning,
    /// Growth of every engine counter in the window (`GameWorld::counters`); rows name them
    /// `counters.<name>`.
    #[serde(default)]
    pub counters: BTreeMap<String, u64>,
    /// Terrain answers composed from the map generator during the window.
    #[serde(default)]
    pub terrain_compositions: u64,
    /// The Rust AI's applied commands by kind (`commands::KINDS`), from the order log.
    #[serde(default)]
    pub ai_commands: BTreeMap<String, u64>,
    pub management: Management,
    pub fights: Fights,
    pub diplomacy_messages: u64,
    pub diplomacy_flares: u64,
    pub match_chat_messages: u64,
    pub allied_relic_victories: u64,
    pub market_lots_traded: u64,
    pub spies_revealed: u64,
    pub steward_strays_adopted: u64,
    pub wildlife_graze_steps: u64,
    pub diffused_research_discounts: u64,
    pub economy: Economy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choke: Option<Crossing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle: Option<Battle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub necks: Option<Necks>,
    /// What the scripted person received: a match only (#1109, step 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer: Option<Viewer>,
}

/// The messages and encoded bytes the scripted person of a match received in the window, as its
/// socket would have written them: a function of the game alone.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Viewer {
    pub messages: u64,
    pub bytes: u64,
    pub bytes_per_tick: u64,
}

fn sample_at(samples: &[Sample], tick: u64) -> Result<&Sample, String> {
    samples
        .iter()
        .find(|sample| sample.tick == tick)
        .ok_or_else(|| format!("no sample was taken at tick {tick}"))
}

/// What grew from `a` to `b` (the counters never shrink).
fn grew(a: u64, b: u64) -> u64 {
    b.saturating_sub(a)
}

/// The choke numbers of ticks `from + 1` through `to`, for a run watched at a choke: `rows` are
/// those ticks and `last` the sample at the end.
fn choke_numbers(rows: &[TickRow], from: u64, last: &Sample) -> Option<(Crossing, Option<Battle>)> {
    let totals = last.choke?;
    let tick_of = |index: usize| from + 1 + index as u64;
    let crossing = |row: &&(usize, &TickRow)| row.1.crossed > 0;
    let indexed: Vec<(usize, &TickRow)> = rows.iter().enumerate().collect();
    let first = indexed
        .iter()
        .find(crossing)
        .map(|(index, _)| tick_of(*index));
    let latest = indexed
        .iter()
        .rfind(crossing)
        .map(|(index, _)| tick_of(*index));
    let peak = minute_peak(rows, |row| row.crossed);
    let arrived = totals.at_goal;
    let crossing = Crossing {
        units_sent: totals.sent,
        crossed: rows.iter().map(|row| row.crossed).sum(),
        crossed_per_minute_peak: peak,
        first_crossing_tick: first,
        last_crossing_tick: latest,
        waiting_near_side: totals.near_side,
        standing_still_inside_ticks: rows
            .iter()
            .map(|row| row.still_inside_peak)
            .max()
            .unwrap_or(0),
        arrived_at_goal: arrived,
        all_arrived: totals.sent > 0 && arrived == totals.sent,
    };
    Some((crossing, Battle::summarize(rows, from, totals)))
}

/// The ticks `from + 1` through `to`, given a sample at each end.
pub(in crate::game_score) fn service(
    record: Record<'_>,
    from: u64,
    to: u64,
) -> Result<Service, String> {
    let rows = record.rows.get(from as usize..to as usize).ok_or_else(|| {
        format!(
            "window {from}-{to} is longer than the {} ticks played",
            record.rows.len()
        )
    })?;
    let (first, last) = (
        sample_at(record.samples, from)?,
        sample_at(record.samples, to)?,
    );
    let inside: Vec<&Sample> = record
        .samples
        .iter()
        .filter(|sample| sample.tick > from && sample.tick <= to)
        .collect();
    let peak = |value: fn(&Sample) -> u64| inside.iter().map(|s| value(s)).max().unwrap_or(0);
    let mut row = TickRow::default();
    let (mut steward, mut general) = (StewardTotals::default(), GeneralTotals::default());
    let mut delivered = [0_u64; 4];
    for tick in rows {
        row.hits += tick.hits;
        row.attackers += tick.attackers;
        row.attack_searches += tick.attack_searches;
        row.combat_visits += tick.combat_visits;
        row.first_blows += tick.first_blows;
        row.first_blow_wait_ticks += tick.first_blow_wait_ticks;
        row.units_born += tick.units_born;
        row.marches += &tick.marches;
        row.short_orders += &tick.short_orders;
        row.chases += &tick.chases;
        row.income_faults += tick.income_faults;
        row.viewer_messages += tick.viewer_messages;
        row.viewer_bytes += tick.viewer_bytes;
        steward += &tick.steward;
        general += &tick.general;
        for (sum, amount) in delivered.iter_mut().zip(tick.delivered) {
            *sum += amount;
        }
    }
    let (villagers, idle) = inside
        .iter()
        .fold((0, 0), |(v, i), s| (v + s.villagers, i + s.idle_villagers));
    let routes = routes_between(&first.routes, &last.routes);
    let delays = |all: &[Delay]| {
        Quantiles::of(
            all.iter()
                .filter(|delay| delay.tick > from && delay.tick <= to)
                .map(|delay| delay.ticks)
                .collect(),
        )
    };
    let orders_by_issuer = ISSUERS
        .iter()
        .zip(first.issuers.iter().zip(&last.issuers))
        .map(|(name, (a, b))| ((*name).to_owned(), issuer_between(a, b)))
        .collect();
    let delivered = Delivered {
        food: delivered[0],
        wood: delivered[1],
        gold: delivered[2],
        stone: delivered[3],
    };
    let (choke, battle) = choke_numbers(rows, from, last).unzip();
    let viewer = (row.viewer_messages > 0).then(|| Viewer {
        messages: row.viewer_messages,
        bytes: row.viewer_bytes,
        bytes_per_tick: row.viewer_bytes / (rows.len() as u64).max(1),
    });
    let counters = group_activity::counters_between(first, last);
    let captures = counters
        .get("domains_captured")
        .copied()
        .unwrap_or_default();
    let razes = counters.get("seats_razed").copied().unwrap_or_default();
    let falls = u128::from(captures) + u128::from(razes);
    let capture_percent = (u128::from(captures) * 100)
        .checked_div(falls)
        .map(|p| p as u64);
    Ok(Service {
        ai_commands: BTreeMap::new(),
        necks: neck_numbers(rows, last),
        viewer,
        choke,
        battle: battle.flatten(),
        size: Size {
            units: last.units,
            castle_unique_units: last.castle_unique_units,
            buildings: last.buildings,
            visible_tiles: last.visible_tiles,
            completed_town_centers: last.completed_town_centers,
            villagers: last.villagers,
            idle_villagers: last.idle_villagers,
            idle_villagers_permille: (idle * 1000).checked_div(villagers).unwrap_or(0),
            villagers_shut_in: last.villagers_shut_in,
            units_in_detail: last.in_watched_province,
            units_as_groups: last.units.saturating_sub(last.in_watched_province),
            units_produced: row.units_born,
            buildings_produced: grew(first.buildings_born, last.buildings_born),
            technologies_researched: grew(
                first.technologies_researched,
                last.technologies_researched,
            ),
            ages_advanced: grew(first.ages_advanced, last.ages_advanced),
            works_defences_repaired: grew(
                first.works_defences_repaired,
                last.works_defences_repaired,
            ),
            navy_passengers_landed: grew(first.navy_passengers_landed, last.navy_passengers_landed),
            vassal_forest_clearing_tiles: last.vassal_forest_clearing_tiles,
            trees_felled: grew(first.trees_felled, last.trees_felled),
        },
        arrival: Arrival {
            orders_given: row.marches.given + row.short_orders.given + row.chases.given,
            marches: row.marches,
            short_orders: row.short_orders,
            chases: row.chases,
            marches_arrived_permille: (row.marches.arrived * 1000).checked_div(row.marches.ended()),
            march_ticks: delays(&record.events.arrivals),
            order_to_first_step_ticks: delays(&record.events.first_steps),
        },
        planning: Planning {
            route_orders: routes.orders,
            route_searches: routes.searches_started,
            solved_when_given: routes.solved_at_issue,
            cache_hits: routes.cache_hits,
            stuck: routes.stuck,
            expired: routes.expired,
            approached: routes.approached,
            waiting_end: last.waiting,
            waiting_peak: peak(|s| s.waiting),
            wait_p95_ticks_end: last.wait_p95_ticks,
            wait_p95_ticks_peak: peak(|s| s.wait_p95_ticks),
            oldest_wait_ticks_peak: peak(|s| s.oldest_wait_ticks),
            failed_searches: routes.failed.iter().sum(),
            failed_search_work: routes.failed_work.iter().sum(),
            failed_search_work_by_kind: routes.failed_work.into(),
            failed_search_work_by_caller: top_callers(
                &first.failed_work_by_caller,
                &last.failed_work_by_caller,
            ),
            failed_route_samples: last.failed_route_samples.clone(),
        },
        counters,
        terrain_compositions: grew(first.terrain_compositions, last.terrain_compositions),
        management: Management {
            steward,
            general,
            orders_by_issuer,
        },
        diplomacy_messages: grew(first.diplomacy_messages, last.diplomacy_messages),
        diplomacy_flares: grew(first.diplomacy_flares, last.diplomacy_flares),
        match_chat_messages: grew(first.match_chat_messages, last.match_chat_messages),
        allied_relic_victories: grew(first.allied_relic_victories, last.allied_relic_victories),
        market_lots_traded: grew(first.market_lots_traded, last.market_lots_traded),
        spies_revealed: grew(first.spies_revealed, last.spies_revealed),
        steward_strays_adopted: grew(first.steward_strays_adopted, last.steward_strays_adopted),
        wildlife_graze_steps: grew(first.wildlife_graze_steps, last.wildlife_graze_steps),
        diffused_research_discounts: grew(
            first.diffused_research_discounts,
            last.diffused_research_discounts,
        ),
        fights: Fights {
            capture_percent,
            hits: row.hits,
            attacker_ticks: row.attackers,
            attack_searches: row.attack_searches,
            combat_visits: row.combat_visits,
            first_blows: row.first_blows,
            first_blow_wait_ticks: row.first_blow_wait_ticks,
            kills: grew(first.kills, last.kills),
            losses: grew(first.losses, last.losses),
            combat_rewards: grew(first.combat_rewards, last.combat_rewards),
            counter_attacks: grew(first.counter_attacks, last.counter_attacks),
        },
        economy: Economy {
            delivered,
            delivered_total: delivered.total(),
            income_faults: row.income_faults,
        },
    })
}
