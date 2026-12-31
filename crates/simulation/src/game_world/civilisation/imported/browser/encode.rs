//! Write the bounded roster that both menus and the SDK consume.
use super::*;

struct Output(Vec<u8>);

impl Output {
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u16(&mut self, value: u16) {
        self.0.extend(value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.0.extend(value.to_le_bytes());
    }

    fn name(&mut self, name: &str) {
        self.u8(name.len() as u8);
        self.0.extend(name.as_bytes());
    }

    fn tech(&mut self, tech: Option<Tech>) {
        self.u8(tech.map_or(u8::MAX, |tech| tech as u8));
    }

    fn stock(&mut self, cost: Stockpile) {
        for value in [cost.food, cost.wood, cost.gold, cost.stone] {
            self.u32(value);
        }
    }

    fn requirement(&mut self, requirement: Option<ResearchPrerequisites>) {
        self.u8(requirement.map_or(0, |value| value.required));
        if let Some(requirement) = requirement {
            self.0.extend(requirement.technologies.to_le_bytes());
        }
    }

    fn list<T>(&mut self, rows: &[T], mut entry: impl FnMut(&mut Self, &T)) {
        self.u16(rows.len() as u16);
        for row in rows {
            entry(self, row);
        }
    }

    fn unit(&mut self, &(kind, ref row): &(UnitKind, NativeBrowserUnit)) {
        self.u16(kind as u16);
        self.u16(row.native_id);
        self.name(&row.name);
        self.0.extend(row.unit_class.to_le_bytes());
        self.u8(row.age as u8);
        let stats = row.combat;
        self.u16(stats.hp);
        self.u16(stats.attack);
        self.0.extend(stats.melee_armour.to_le_bytes());
        self.u16(stats.pierce_armour);
        self.u32(stats.attack_period_centiseconds);
        self.u32(stats.speed_hundredths.unwrap_or(u32::MAX));
        self.0.extend([
            stats.attack_kind as u8,
            stats.range,
            stats.min_range,
            stats.los,
        ]);
        self.u32(stats.training.map_or(0, |training| training.seconds));
        if let Some(training) = stats.training {
            let cost = training.cost;
            self.stock(Stockpile {
                food: cost.food,
                wood: cost.wood,
                gold: cost.gold,
                stone: cost.stone,
            });
        }
        self.list(&row.training_sites, |output, &(site, button)| {
            output.u8(site.building as u8);
            output.tech(site.required);
            output.0.extend(site.seconds.to_le_bytes());
            output.u8(button);
        });
        self.tech(row.required);
        self.requirement(row.counted_prerequisites);
        self.u16((row.stat_effects.len() / 6) as u16);
        self.0.extend_from_slice(&row.stat_effects);
    }

    fn building(&mut self, &(kind, ref row): &(BuildingKind, NativeBrowserBuilding)) {
        self.u8(kind as u8);
        self.0.extend(row.footprint);
        let accepts = row
            .accepts
            .iter()
            .enumerate()
            .fold(0, |bits, (i, &v)| bits | u8::from(v) << (i + 2));
        let attributes = u8::from(row.shoreline)
            | u8::from(row.attack.is_some()) << 1
            | u8::from(row.buildable) << 6;
        self.u8(attributes | accepts);
        self.u16(row.native_id);
        self.name(&row.name);
        self.u8(row.age as u8);
        self.stock(row.cost);
        self.u16(row.hp);
        self.tech(row.required);
        self.u16(row.population_support);
        self.u8(row.button);
        self.u8(row.garrison);
        if let Some(attack) = row.attack {
            self.u16(attack.attack);
            self.0
                .extend([attack.kind as u8, attack.min_range, attack.range]);
            self.u32(attack.period_centiseconds);
        }
    }

    fn research(&mut self, &(tech, ref row): &(Tech, NativeBrowserResearch)) {
        self.u8(tech as u8);
        self.u16(row.native_id);
        self.name(&row.name);
        let effect = row.effect.as_bytes();
        self.u16(effect.len() as u16);
        self.0.extend(effect);
    }

    fn civilisation(&mut self, &(id, ref seat): &(u16, NativeBrowserSeat)) {
        self.u16(id);
        self.u8(u8::from(seat.builtin_lines));
        self.list(&seat.units, Output::unit);
        self.list(&seat.buildings, Output::building);
        self.list(&seat.research, Output::research);
        self.list(&seat.replacements, |output, step| {
            output.u16(step.upgrade.from as u16);
            output.u16(step.upgrade.to as u16);
            output.requirement(Some(step.requirement));
        });
        self.list(&seat.building_upgrades, |output, step| {
            output
                .0
                .extend([step.from as u8, step.to as u8, step.tech as u8]);
        });
        self.u8(u8::from(seat.prices.research_cost_factors.is_some()));
        if let Some(factors) = seat.prices.research_cost_factors {
            for factor in factors {
                self.0.extend(factor.to_le_bytes());
            }
        }
        self.u16(seat.prices.by_target.len() as u16);
        for (&target, effects) in &seat.prices.by_target {
            match target {
                PriceTarget::Unit(kind) => {
                    self.u8(0);
                    self.u16(kind as u16);
                }
                PriceTarget::Building(kind) => {
                    self.u8(1);
                    self.u8(kind as u8);
                }
            }
            self.list(effects, |output, effect| {
                let (mode, amount) = match effect.change {
                    NativeStatChange::Set(amount) => (0, amount),
                    NativeStatChange::Add(amount) => (1, amount),
                    NativeStatChange::Multiply(amount) => (2, amount),
                };
                output.0.extend([
                    effect.tech as u8,
                    effect.resource.map_or(255, |resource| resource as u8),
                    mode,
                ]);
                output.0.extend(amount.to_le_bytes());
            });
        }
    }
}

pub(super) fn encode(content: &NativeBrowserContent) -> Vec<u8> {
    let mut output = Output(Vec::new());
    output.u16(content.owner);
    output.list(&content.seats, |output, &(player, id)| {
        output.u16(player.0);
        output.u16(id);
    });
    output.list(&content.civilisations, Output::civilisation);
    output.list(&content.buttons, |output, &(tech, button)| {
        output.0.extend([tech as u8, button]);
    });
    output.0
}
