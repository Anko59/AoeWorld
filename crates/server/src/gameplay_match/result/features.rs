//! The raw per-seat features a closeness score is made of, read from the world in one pass.
//! Nothing here decides anything: the values are counts, prices and sums, and
//! `closeness.rs` turns them into shares.
use aoe_core::PlayerId;
use aoe_simulation::{Age, BuildingKind, GameUnit, GameWorld, RelicVictory, UnitKind, UnitTask};
use std::collections::BTreeMap;

/// How a feature becomes a number in [0, 1] among the seats (`closeness.rs`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scale {
    /// The seat's share of the sum over the living seats.
    Share,
    /// One minus that share: more is worse. Nothing lost at all scores 1.
    Penalty,
    /// Already a fraction of the seat's own progress.
    Fraction,
}

/// Every feature, in `Features::values` order, with its scale. The names are the keys of
/// `closeness_weights.json`.
pub(crate) const FEATURES: [(&str, Scale); 10] = [
    ("military", Scale::Share),
    ("workers", Scale::Share),
    ("income", Scale::Share),
    ("banked", Scale::Share),
    ("territory", Scale::Share),
    ("age", Scale::Share),
    ("techs", Scale::Share),
    ("kills", Scale::Share),
    ("losses", Scale::Penalty),
    ("countdown", Scale::Fraction),
];

pub(crate) type Values = [f64; FEATURES.len()];

/// What one seat has, before any share is taken.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Features {
    /// Price-equivalent of the living soldiers, weighted by their health fraction.
    pub military: f64,
    /// Villagers at work plus Stewards.
    pub workers: f64,
    /// Resources credited over the last minute of game time.
    pub income: f64,
    /// Stockpile, all four resources summed. Not capped: a cap is a constant the behaviour gate
    /// refuses, and hoarding is a question for the weights (Task 2).
    pub banked: f64,
    /// Completed Town Centers and Castles.
    pub territory: f64,
    /// The age index: Dark 0, Feudal 1, Castle 2, Imperial 3.
    pub age: f64,
    /// Researched technologies.
    pub techs: f64,
    /// Units and buildings this seat has killed.
    pub kills: f64,
    /// Units and buildings this seat has lost.
    pub losses: f64,
    /// Progress of the relic countdown, 0 to 1, for the holder only.
    pub countdown: f64,
}

impl Features {
    pub(crate) fn values(&self) -> Values {
        [
            self.military,
            self.workers,
            self.income,
            self.banked,
            self.territory,
            self.age,
            self.techs,
            self.kills,
            self.losses,
            self.countdown,
        ]
    }

    /// The named values, for the record.
    pub(crate) fn named(&self) -> BTreeMap<&'static str, f64> {
        FEATURES
            .iter()
            .map(|(name, _)| *name)
            .zip(self.values())
            .collect()
    }
}

/// One seat as the closeness score sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seat {
    pub player: PlayerId,
    /// Whether the realm can still act: a Villager, a fighting unit other than a Scout, or a
    /// building that trains units. One with none of them can never come back: it is eliminated,
    /// whatever farms, houses or walls still stand.
    pub alive: bool,
    pub features: Features,
}

/// Units with no military value: they are counted as workers or not at all.
fn civilian(kind: UnitKind) -> bool {
    matches!(
        kind,
        UnitKind::Villager
            | UnitKind::Steward
            | UnitKind::Vassal
            | UnitKind::Governor
            | UnitKind::Abbot
            | UnitKind::Ranger
            | UnitKind::Captain
            | UnitKind::Merchant
            | UnitKind::Pioneer
            | UnitKind::Chancellor
            | UnitKind::Marshal
            | UnitKind::Admiral
            | UnitKind::Spymaster
            | UnitKind::HighChaplain
            | UnitKind::MasterOfCoin
            | UnitKind::Engineer
            | UnitKind::Spy
            | UnitKind::FishingShip
            | UnitKind::TransportShip
            | UnitKind::TradeCart
            | UnitKind::TradeCog
    )
}

fn working(task: UnitTask) -> bool {
    matches!(
        task,
        UnitTask::Gathering
            | UnitTask::Returning
            | UnitTask::Carrying
            | UnitTask::Farming
            | UnitTask::Hunting
            | UnitTask::Fishing
            | UnitTask::Shepherding
            | UnitTask::Building
            | UnitTask::Seeding
    )
}

/// The price of one unit in all four resources, from the shared rules table.
fn price(kind: UnitKind) -> f64 {
    let Some(kind) = aoe_sdk::UnitKind::from_code(kind as u16) else {
        return 0.0;
    };
    let cost = aoe_sdk::rules::unit_cost(kind);
    f64::from(cost.food) + f64::from(cost.wood) + f64::from(cost.gold) + f64::from(cost.stone)
}

fn age_index(age: Age) -> f64 {
    match age {
        Age::Dark => 0.0,
        Age::Feudal => 1.0,
        Age::Castle => 2.0,
        Age::Imperial => 3.0,
    }
}

/// The relic countdown's progress for `player`: zero unless it holds the countdown.
fn countdown(world: &GameWorld, player: PlayerId, tick_hz: u32) -> f64 {
    let total = aoe_simulation::RELIC_VICTORY_SECONDS * u64::from(tick_hz);
    match world.relic_victory() {
        Some(RelicVictory::Won(holder)) if holder == player => 1.0,
        Some(RelicVictory::Holding {
            player: holder,
            deadline,
        }) if holder == player && total > 0 => {
            let left = deadline.0.saturating_sub(world.tick().0);
            (1.0 - left as f64 / total as f64).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// What one unit adds to its owner's features. Garrisoned units count the same as
/// the units on the map.
fn add_unit(features: &mut Features, unit: &GameUnit) {
    if unit.kind == UnitKind::Steward || (unit.kind == UnitKind::Villager && working(unit.task)) {
        features.workers += 1.0;
    }
    if !civilian(unit.kind) && unit.max_hp > 0 {
        let health = f64::from(unit.hp) / f64::from(unit.max_hp);
        features.military += price(unit.kind) * health;
    }
}

/// Whether a realm holding this unit is still in the game: he fights, or can build it up again.
pub(crate) fn keeps_alive(kind: UnitKind) -> bool {
    kind.builds() || !(civilian(kind) || kind == UnitKind::Scout)
}

fn trains(kind: BuildingKind) -> bool {
    !aoe_simulation::trainable_units(kind).is_empty()
}

#[derive(Default)]
struct Tally {
    able: bool,
    features: Features,
}

/// Every seat in `players`, in the order given, read from `world` in one pass over its units,
/// buildings and economy. `tick_hz` is the rate the world runs at.
pub(crate) fn read(world: &GameWorld, players: &[PlayerId], tick_hz: u32) -> Vec<Seat> {
    let mut tallies: BTreeMap<PlayerId, Tally> =
        players.iter().map(|&p| (p, Tally::default())).collect();
    // The value of a wounded soldier depends on its own remaining health.
    for unit in world.field_units().filter(|u| u.hp > 0) {
        if let Some(t) = tallies.get_mut(&unit.player) {
            t.able |= keeps_alive(unit.kind);
            add_unit(&mut t.features, &unit);
        }
    }
    for building in world.buildings().filter(|b| b.hp > 0) {
        if let Some(t) = tallies.get_mut(&building.player) {
            t.able |= trains(building.kind);
            if building.is_complete()
                && matches!(
                    building.kind,
                    BuildingKind::TownCenter | BuildingKind::Castle
                )
            {
                t.features.territory += 1.0;
            }
        }
        // Shelter occupants keep their population and identity outside map storage.
        for garrisoned in building.garrison.iter().filter(|g| g.unit.hp > 0) {
            if let Some(t) = tallies.get_mut(&garrisoned.unit.player) {
                t.able |= keeps_alive(garrisoned.unit.kind);
                add_unit(&mut t.features, &garrisoned.unit);
            }
        }
    }
    for economy in world.players() {
        if let Some(t) = tallies.get_mut(&economy.player) {
            let stock = economy.stockpile;
            t.features.banked = [stock.food, stock.wood, stock.gold, stock.stone]
                .iter()
                .map(|&amount| f64::from(amount))
                .sum();
            t.features.age = age_index(economy.age);
            t.features.techs = f64::from(economy.researched.count_ones());
        }
    }
    players
        .iter()
        .map(|&player| {
            let mut tally = tallies.remove(&player).unwrap_or_default();
            let (kills, losses) = world.player_combat_totals(player);
            // The economy's delivery record covers the last minute of game time.
            let income: u64 = world.recent_deliveries(player).iter().sum();
            tally.features.income = income as f64;
            tally.features.kills = kills as f64;
            tally.features.losses = losses as f64;
            tally.features.countdown = countdown(world, player, tick_hz);
            Seat {
                player,
                alive: tally.able,
                features: tally.features,
            }
        })
        .collect()
}

/// Living units and standing buildings of each seat by kind, in the order of `players`: what a
/// realm is made of, for telling styles of play apart. It enters no score.
pub(crate) fn census(world: &GameWorld, players: &[PlayerId]) -> Vec<BTreeMap<String, u32>> {
    let mut seats: BTreeMap<PlayerId, BTreeMap<String, u32>> =
        players.iter().map(|&p| (p, BTreeMap::new())).collect();
    let mut count = |player: PlayerId, kind: String, n: u32| {
        if let Some(seat) = seats.get_mut(&player) {
            *seat.entry(kind).or_default() += n;
        }
    };
    for unit in world.units().filter(|u| u.hp > 0) {
        count(
            unit.player,
            format!("{:?}", unit.kind),
            world.file_size(unit.id) as u32,
        );
    }
    for building in world.buildings().filter(|b| b.hp > 0) {
        if building.is_complete() {
            count(building.player, format!("{:?}", building.kind), 1);
        }
        for garrisoned in building.garrison.iter().filter(|g| g.unit.hp > 0) {
            count(
                garrisoned.unit.player,
                format!("{:?}", garrisoned.unit.kind),
                1,
            );
        }
    }
    players
        .iter()
        .map(|player| seats.remove(player).unwrap_or_default())
        .collect()
}
