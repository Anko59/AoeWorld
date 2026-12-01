use super::{Civilisation, NativeEffectCommand, NativeObject, TreeKind, bindings};
use aoe_core::ResourceKind;
use aoe_simulation::{
    Age, DamageKind, Stockpile, VILLAGE_RULES,
    civilisation::{CivilisationRules, NativeUnitStat},
};

const RESOURCES: [ResourceKind; 4] = [
    ResourceKind::Food,
    ResourceKind::Wood,
    ResourceKind::Gold,
    ResourceKind::Stone,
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
        for &(op, object, class, attribute, value) in &self.passive {
            if !value.is_finite() {
                return Err(format!("non-finite civilisation bonus for {}", self.id));
            }
            match op {
                0 | 4 | 5 => {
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
                101 => {
                    if let Some(row) = self.research.get_mut(&(object as u16))
                        && let Some(cost) = genie_resource(&mut row.cost, class)
                    {
                        *cost = scalar(*cost, if attribute == 0 { 0 } else { 4 }, value);
                    }
                }
                _ => {}
            }
        }
        Ok(())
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
        let paired_mining_effect = self
            .team
            .iter()
            .any(|&(op, resource, _, _, _)| matches!(op, 1 | 6 | 11 | 16) && resource == 47);
        for (resource, worker) in RESOURCES.into_iter().zip([120, 123, 579, 124]) {
            if let Some(factor) = work_rate(&self.passive, worker) {
                rules.set_gather_multiplier(resource, factor);
            }
            if !(paired_mining_effect && resource == ResourceKind::Gold)
                && let Some(factor) = work_rate(&self.team, worker)
            {
                rules.set_team_gather_multiplier(resource, factor);
            }
        }
    }

    pub(super) fn apply_team_sight(&self, rules: &mut CivilisationRules) {
        for &(kind, id) in bindings::UNITS {
            let class = self.objects.get(&id).map_or(-1, |row| row.unit_class);
            let tiles = self
                .team
                .iter()
                .filter(|&&(op, object, group, attr, _)| {
                    matches!(op, 4 | 14) && attr == 1 && matches_object(id, class, object, group)
                })
                .map(|row| row.4)
                .sum::<f32>()
                .round()
                .clamp(-64.0, 64.0) as i16;
            if tiles != 0 {
                rules.set_team_sight(kind, tiles);
            }
        }
    }

    pub(super) fn apply_age_unit_effects(&self, rules: &mut CivilisationRules) {
        for &(kind, native_id) in bindings::UNITS {
            let id = if kind == aoe_simulation::UnitKind::TrebuchetUnpacked {
                42
            } else {
                native_id
            };
            let Some(unit) = self.objects.get(&id) else {
                continue;
            };
            let principal = match aoe_simulation::unit_combat(kind).attack_kind {
                DamageKind::Melee => 4,
                DamageKind::Pierce => 3,
            };
            let effects = super::imported::effects::age_unit_effects(self, id, unit)
                .filter(|effect| {
                    matches!(effect.stat, NativeUnitStat::HitPoints)
                        || effect.stat == NativeUnitStat::Attack(principal)
                })
                .collect();
            rules.set_age_unit_effects(kind, effects);
        }
    }
}

fn matches_object(id: u16, row_class: i16, object: i16, class: i16) -> bool {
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

fn work_rate(commands: &[NativeEffectCommand], worker: i16) -> Option<u32> {
    let mut factors = commands
        .iter()
        .filter_map(|&(op, id, class, attr, factor)| {
            (matches!(op, 5 | 15)
                && attr == 13
                && (id == worker || (id < 0 && class == 4))
                && factor.is_finite()
                && factor >= 0.0)
                .then_some((f64::from(factor) * 10_000.0).round() as u32)
        });
    let first = factors.next()?;
    Some(factors.fold(first, |a, b| {
        u32::try_from(u64::from(a) * u64::from(b) / 10_000).unwrap_or(u32::MAX)
    }))
}
