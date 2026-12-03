use aoe_simulation::RealmStatistics;
use serde::{Deserialize, Serialize};

pub(super) const GAUGES: usize = 23;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Gauge {
    pub first: [u64; 2],
    pub last: [u64; 2],
    pub min: [u64; 2],
    pub max: [u64; 2],
}

impl Gauge {
    fn at(tick: u64, value: u64) -> Self {
        let point = [tick, value];
        Self {
            first: point,
            last: point,
            min: point,
            max: point,
        }
    }

    fn merge(&mut self, next: Self) {
        self.last = next.last;
        if next.min[1] < self.min[1] {
            self.min = next.min;
        }
        if next.max[1] > self.max[1] {
            self.max = next.max;
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Window {
    pub start: u64,
    pub tick: u64,
    pub gap: Option<[u64; 2]>,
    pub gauges: [Gauge; GAUGES],
    pub deliveries: [u64; 4],
    pub villager_deliveries: [u64; 4],
    pub villager_ticks: u64,
    pub measured_ticks: u64,
}

impl Window {
    pub(super) fn new(start: u64, tick: u64, gap: Option<[u64; 2]>, row: RealmStatistics) -> Self {
        let [food, wood, gold, stone] = row.stock.map(u64::from);
        let [pop, cap] = row.population.map(u64::from);
        let [infantry, ranged, cavalry, siege, other] = row.composition.map(u64::from);
        let [army_food, army_wood, army_gold, army_stone] = row.army_cost;
        let values = [
            food,
            wood,
            gold,
            stone,
            pop,
            cap,
            u64::from(row.villagers),
            infantry,
            ranged,
            cavalry,
            siege,
            other,
            army_food,
            army_wood,
            army_gold,
            army_stone,
            row.army_cost.iter().sum(),
            row.tiles,
            u64::from(row.share_ppm),
            row.reportable_kills,
            row.losses,
            row.cargo_losses,
            row.voluntary,
        ];
        Self {
            start,
            tick,
            gap,
            gauges: values.map(|value| Gauge::at(tick, value)),
            deliveries: row.deliveries,
            villager_deliveries: row.villager_deliveries,
            villager_ticks: row.villager_ticks,
            measured_ticks: tick.saturating_sub(start),
        }
    }

    pub(super) fn merge(&mut self, next: &Self) {
        if self.tick < next.start {
            self.mark_gap([self.tick, next.start]);
        }
        if let Some(gap) = next.gap {
            self.mark_gap(gap);
        }
        self.tick = next.tick;
        for (gauge, new) in self.gauges.iter_mut().zip(next.gauges) {
            gauge.merge(new);
        }
        for (sum, n) in self.deliveries.iter_mut().zip(next.deliveries) {
            *sum += n;
        }
        for (sum, n) in self
            .villager_deliveries
            .iter_mut()
            .zip(next.villager_deliveries)
        {
            *sum += n;
        }
        self.villager_ticks += next.villager_ticks;
        self.measured_ticks += next.measured_ticks;
    }

    fn mark_gap(&mut self, gap: [u64; 2]) {
        self.gap = Some(
            self.gap
                .map_or(gap, |old| [old[0].min(gap[0]), old[1].max(gap[1])]),
        );
    }
}

/// Keep the whole interval even if an unaligned range crosses many levels or
/// the page straddles several restored branches.
pub(super) fn push_bounded(
    windows: &mut Vec<Window>,
    window: Window,
    stride: usize,
    ordinal: usize,
) {
    match windows.last_mut() {
        Some(current) if !ordinal.is_multiple_of(stride) => current.merge(&window),
        _ => windows.push(window),
    }
}
