use super::{Civilisation, NativeEffectCommand, NativeObject, TreeKind, bindings};
use aoe_core::ResourceKind;
use aoe_simulation::{
    Age, Stockpile, VILLAGE_RULES,
    civilisation::{CivilisationRules, GatherSource},
};
use std::collections::BTreeSet;

const BUILDERS: [i16; 2] = [118, 212];

// Paired villager variants for each job and the associated native yield resources.
const GATHER_WORK: [(GatherSource, [i16; 2], &[i16]); 8] = [
    (
        GatherSource::Resource(ResourceKind::Food),
        [120, 354],
        &[190, 296],
    ),
    (
        GatherSource::Resource(ResourceKind::Wood),
        [123, 218],
        &[189],
    ),
    (
        GatherSource::Resource(ResourceKind::Gold),
        [579, 581],
        &[47],
    ),
    (
        GatherSource::Resource(ResourceKind::Stone),
        [124, 220],
        &[79],
    ),
    (GatherSource::Farm, [214, 259], &[190]),
    (GatherSource::Hunt, [122, 216], &[190, 268]),
    (GatherSource::Herd, [592, 590], &[190, 216]),
    (GatherSource::ShoreFish, [56, 57], &[190, 219]),
];

impl Civilisation {
    pub(super) fn apply_passive_objects(&mut self) -> Result<(), String> {
        if self.passive.len() > 4096
            || self.team.len() > 256
            || self
                .age_passive
                .iter()
                .any(|commands| commands.len() > 4096)
        {
            return Err(format!(
                "too many civilisation bonus commands for {}",
                self.id
            ));
        }
        // A zero-duration native grant must not become a free timed button.
        let instant: BTreeSet<_> = self
            .passive
            .iter()
            .filter_map(|&(op, id, _, mode, value)| {
                (op == 103 && mode == 0 && value == 0.0).then_some(id)
            })
            .collect();
        for &(op, object, class, attribute, value) in &self.passive {
            if !value.is_finite() {
                return Err(format!("non-finite civilisation bonus for {}", self.id));
            }
            match op {
                0 | 4 | 5 if attribute != 101 => {
                    if object >= 0 {
                        if let Some(row) = self.objects.get_mut(&(object as u16)) {
                            apply_attribute(row, op, attribute, value);
                        }
                    } else if class >= 0 {
                        for row in self
                            .objects
                            .values_mut()
                            .filter(|row| row.unit_class == class)
                        {
                            apply_attribute(row, op, attribute, value);
                        }
                    }
                }
                102 if (0.0..=f32::from(u16::MAX)).contains(&value) && value.fract() == 0.0 => {
                    for row in &mut self.tree {
                        if row.kind == TreeKind::Tech && row.id == value as u16 {
                            row.available = false;
                        }
                    }
                }
                101 if object >= 0 && !instant.contains(&object) => {
                    let operation = match attribute {
                        0 => 0,
                        1 => 4,
                        2 => 5,
                        _ => continue,
                    };
                    if let Some(row) = self.research.get_mut(&(object as u16)) {
                        if class == -1 {
                            let cost = &mut row.cost;
                            for amount in [
                                &mut cost.food,
                                &mut cost.wood,
                                &mut cost.gold,
                                &mut cost.stone,
                            ] {
                                if *amount != 0 {
                                    *amount = scalar(*amount, operation, value);
                                }
                            }
                        } else if let Some(cost) = genie_resource(&mut row.cost, class) {
                            *cost = scalar(*cost, operation, value);
                        }
                    }
                }
                _ => {}
            }
        }
        self.apply_creation_times();
        Ok(())
    }

    fn apply_creation_times(&mut self) {
        let commands: Vec<_> = self
            .passive
            .iter()
            .copied()
            .filter(|&(op, _, _, attribute, _)| matches!(op, 0 | 4 | 5) && attribute == 101)
            .collect();
        let builder_rate = work_rate(&self.passive, BUILDERS, &[]).filter(|&rate| rate > 0);
        if commands.is_empty() && builder_rate.is_none() {
            return;
        }
        for (&id, row) in &mut self.objects {
            let changes = commands.iter().filter(|&&(_, object, class, _, _)| {
                matches_object(id, row.unit_class, object, class)
            });
            for site in row.locations.iter_mut().filter(|site| site.seconds > 0) {
                let mut seconds = changes
                    .clone()
                    .fold(f64::from(site.seconds), |seconds, &(op, _, _, _, value)| {
                        signed(seconds, op, f64::from(value))
                    });
                // In the runtime, a faster builder reduces the work needed for the foundation.
                if BUILDERS.contains(&site.building)
                    && let Some(rate) = builder_rate
                {
                    seconds *= 10_000.0 / f64::from(rate);
                }
                site.seconds = seconds.round().max(1.0) as i16;
            }
        }
    }

    pub(super) fn apply_passive_economy(&self, rules: &mut CivilisationRules) {
        let mut starting = VILLAGE_RULES.starting_stockpile;
        for &(op, id, mode, _, value) in &self.passive {
            if op == 1
                && matches!(mode, 0 | 1)
                && let Some(resource) = genie_resource(&mut starting, id)
            {
                *resource = scalar(*resource, if mode == 0 { 0 } else { 4 }, value);
            }
        }
        if starting != VILLAGE_RULES.starting_stockpile {
            rules.set_starting_stockpile(starting);
        }
        for (age, commands) in [Age::Feudal, Age::Castle, Age::Imperial]
            .into_iter()
            .zip(&self.age_passive)
        {
            let mut resources = [0_i32; 4];
            for &(op, id, mode, _, amount) in commands {
                if op != 1 || mode != 1 {
                    continue;
                }
                let slot = match id {
                    0 => 0,
                    1 => 1,
                    2 => 3,
                    3 => 2,
                    _ => continue,
                };
                resources[slot] = resources[slot].saturating_add(amount.round() as i32);
            }
            rules.set_age_resources(age, resources);
        }
        for (source, workers, yield_ids) in GATHER_WORK {
            if let Some(factor) = work_rate(&self.passive, workers, yield_ids) {
                rules.set_gather_source_multiplier(source, factor);
            }
            if let Some(factor) = work_rate(&self.team, workers, yield_ids) {
                rules.set_team_gather_source_multiplier(source, factor);
            }
        }
    }

    pub(super) fn apply_team_sight(&self, rules: &mut CivilisationRules) {
        for &(kind, id) in bindings::UNITS {
            let tiles = self.team_sight(id);
            if tiles != 0 {
                rules.set_team_sight(kind, tiles);
            }
        }
        for &(kind, id) in bindings::BUILDINGS {
            let tiles = self.team_sight(id);
            if tiles != 0 {
                rules.set_team_building_sight(kind, tiles);
            }
        }
    }

    fn team_sight(&self, id: u16) -> i16 {
        let class = self.objects.get(&id).map_or(-1, |row| row.unit_class);
        self.team
            .iter()
            .filter(|&&(op, object, group, attr, _)| {
                matches!(op, 4 | 14) && attr == 1 && matches_object(id, class, object, group)
            })
            .map(|row| row.4)
            .sum::<f32>()
            .round()
            .clamp(-64.0, 64.0) as i16
    }
}

pub(super) fn matches_object(id: u16, row_class: i16, object: i16, class: i16) -> bool {
    if object >= 0 {
        id == object as u16
    } else {
        class >= 0 && class == row_class
    }
}

fn scalar(base: u32, op: u8, value: f32) -> u32 {
    signed(f64::from(base), op, f64::from(value)).round() as u32
}

fn signed(base: f64, op: u8, value: f64) -> f64 {
    match op {
        0 => value,
        4 => base + value,
        5 => base * value,
        _ => base,
    }
}

fn hundredths(base: i32, op: u8, value: f32) -> i32 {
    let value = f64::from(value);
    signed(
        f64::from(base),
        op,
        if op == 5 { value } else { value * 100.0 },
    )
    .round() as i32
}

fn apply_attribute(row: &mut NativeObject, op: u8, attribute: i16, value: f32) {
    match attribute {
        0 => {
            row.hp = signed(f64::from(row.hp), op, f64::from(value))
                .round()
                .max(1.0) as i16
        }
        1 => {
            row.los_hundredths = scalar(
                row.los_hundredths.max(0) as u32,
                op,
                if op == 5 { value } else { value * 100.0 },
            ) as i32
        }
        5 => {
            if let Some(speed) = &mut row.speed_hundredths {
                *speed = hundredths(*speed, op, value).max(0);
            }
        }
        8 | 9 => {
            let Some(combat) = &mut row.combat else {
                return;
            };
            let classes = if attribute == 9 {
                &mut combat.attacks
            } else {
                &mut combat.armours
            };
            let packed = value as i32;
            let class = (packed.unsigned_abs() >> 8) as i16;
            let amount = f64::from((packed.unsigned_abs() & 255) as i32 * packed.signum());
            if let Some((_, stat)) = classes.iter_mut().find(|(id, _)| *id == class) {
                *stat = signed(
                    f64::from(*stat),
                    op,
                    if op == 5 { amount / 100.0 } else { amount },
                )
                .round() as i16;
            }
        }
        10 => {
            if let Some(combat) = &mut row.combat {
                combat.reload_centiseconds =
                    hundredths(combat.reload_centiseconds, op, value).max(1);
            }
        }
        11 | 22 | 44 | 115 => {
            if let Some(combat) = &mut row.combat {
                match attribute {
                    11 => {
                        combat.accuracy =
                            scalar(u32::from(combat.accuracy), op, value).min(100) as u8
                    }
                    22 => {
                        combat.blast.radius_hundredths =
                            hundredths(i32::from(combat.blast.radius_hundredths), op, value)
                                .clamp(0, i32::from(u16::MAX)) as u16
                    }
                    44 => {
                        combat.blast.attack_level =
                            scalar(u32::from(combat.blast.attack_level), op, value)
                                .min(u32::from(u8::MAX)) as u8
                    }
                    115 => {
                        combat.blast.damage_hundredths =
                            hundredths(combat.blast.damage_hundredths, op, value)
                    }
                    _ => unreachable!(),
                }
            }
        }
        100 if op == 5 && value >= 0.0 => {
            for cost in [
                &mut row.cost.food,
                &mut row.cost.wood,
                &mut row.cost.gold,
                &mut row.cost.stone,
            ] {
                *cost = scalar(*cost, op, value);
            }
        }
        100 => {
            let mut prices = [
                &mut row.cost.food,
                &mut row.cost.wood,
                &mut row.cost.gold,
                &mut row.cost.stone,
            ]
            .into_iter()
            .filter(|cost| **cost != 0);
            if let Some(cost) = prices.next()
                && prices.next().is_none()
            {
                *cost = scalar(*cost, op, value);
            }
        }
        103..=106 => {
            let cost = match attribute {
                103 => &mut row.cost.food,
                104 => &mut row.cost.wood,
                105 => &mut row.cost.gold,
                _ => &mut row.cost.stone,
            };
            *cost = scalar(*cost, op, value);
        }
        _ => {}
    }
}

fn genie_resource(pile: &mut Stockpile, id: i16) -> Option<&mut u32> {
    match id {
        0 => Some(&mut pile.food),
        1 => Some(&mut pile.wood),
        2 => Some(&mut pile.stone),
        3 => Some(&mut pile.gold),
        _ => None,
    }
}

fn work_rate(
    commands: &[NativeEffectCommand],
    [primary, alternate]: [i16; 2],
    yield_ids: &[i16],
) -> Option<u32> {
    let matches_worker = |op, attr| matches!(op, 5 | 15) && attr == 13;
    // Both models perform the same job. Repeated commands for the alternate
    // model must not stack with those for the primary model.
    let worker = if commands
        .iter()
        .any(|&(op, id, _, attr, _)| id == primary && matches_worker(op, attr))
    {
        primary
    } else {
        alternate
    };
    // A work-rate reduction can compensate for harvesting more from each
    // node. Keep the two effects together until yields are represented.
    let coupled_yield = commands.iter().any(|&(op, resource, _, _, value)| {
        matches!(op, 6 | 16) && value > 1.0 && yield_ids.contains(&resource)
    });
    let mut factors = commands
        .iter()
        .filter_map(|&(op, id, class, attr, factor)| {
            (matches_worker(op, attr)
                && (id == worker || (id < 0 && class == 4))
                && factor.is_finite()
                && factor >= 0.0
                && !(coupled_yield && factor < 1.0))
                .then_some((f64::from(factor) * 10_000.0).round() as u32)
        });
    let first = factors.next()?;
    Some(factors.fold(first, |a, b| {
        u32::try_from(u64::from(a) * u64::from(b) / 10_000).unwrap_or(u32::MAX)
    }))
}
