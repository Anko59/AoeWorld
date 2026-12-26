//! Bounded, little-endian roster projection. Physics and save data have their own codecs.
use super::*;
use crate::{DamageKind, UnitCost, UnitTraining};
use aoe_core::ResourceKind;

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.0.split_first_chunk()?;
        self.0 = tail;
        Some(*head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.array()?))
    }

    fn name(&mut self) -> Option<String> {
        let n = usize::from(self.u8()?);
        (1..=128).contains(&n).then_some(())?;
        Some(std::str::from_utf8(self.take(n)?).ok()?.to_owned())
    }

    fn age(&mut self) -> Option<Age> {
        [Age::Dark, Age::Feudal, Age::Castle, Age::Imperial]
            .get(usize::from(self.u8()?))
            .copied()
    }

    fn tech(&mut self) -> Option<Option<Tech>> {
        let code = self.u8()?;
        if code == u8::MAX {
            return Some(None);
        }
        Some(Some(Tech::from_code(code)?))
    }

    fn stock(&mut self) -> Option<Stockpile> {
        let bytes = self.array::<16>()?;
        let [food, wood, gold, stone] = bytes.as_chunks::<4>().0 else {
            unreachable!("four resources")
        };
        Some(Stockpile {
            food: u32::from_le_bytes(*food),
            wood: u32::from_le_bytes(*wood),
            gold: u32::from_le_bytes(*gold),
            stone: u32::from_le_bytes(*stone),
        })
    }

    fn requirement(&mut self) -> Option<Option<ResearchPrerequisites>> {
        let required = self.u8()?;
        if required == 0 {
            return Some(None);
        }
        let technologies = u128::from_le_bytes(self.array()?);
        (u32::from(required) <= technologies.count_ones()).then_some(Some(ResearchPrerequisites {
            technologies,
            required,
        }))
    }

    fn list<T>(
        &mut self,
        limit: usize,
        mut entry: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let count = usize::from(self.u16()?);
        if count > limit || count > self.0.len() {
            return None;
        }
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            rows.push(entry(self)?);
        }
        Some(rows)
    }

    fn keyed<K: Ord, T>(
        &mut self,
        limit: usize,
        entry: impl FnMut(&mut Self) -> Option<(K, T)>,
    ) -> Option<Vec<(K, T)>> {
        let rows = self.list(limit, entry)?;
        rows.windows(2).all(|r| r[0].0 < r[1].0).then_some(rows)
    }

    fn unit(&mut self) -> Option<(UnitKind, NativeBrowserUnit)> {
        let kind = UnitKind::from_code(self.u16()?).filter(|kind| kind.is_imported())?;
        let native_id = self.u16()?;
        let name = self.name()?;
        let age = self.age()?;
        let stats = self.array::<24>()?;
        let [hp, attack, melee_armour, pierce_armour] = stats[..8].as_chunks::<2>().0 else {
            unreachable!("four combat values")
        };
        let [period, speed, _, seconds] = stats[8..].as_chunks::<4>().0 else {
            unreachable!("four combat words")
        };
        let attack_kind = [DamageKind::Melee, DamageKind::Pierce]
            .get(usize::from(stats[16]))
            .copied()?;
        let seconds = u32::from_le_bytes(*seconds);
        let speed = u32::from_le_bytes(*speed);
        let training = if seconds == 0 {
            None
        } else {
            let cost = self.stock()?;
            Some(UnitTraining {
                cost: UnitCost {
                    food: cost.food,
                    wood: cost.wood,
                    gold: cost.gold,
                    stone: cost.stone,
                },
                seconds,
            })
        };
        let combat = UnitCombat {
            kind,
            hp: u16::from_le_bytes(*hp),
            attack: u16::from_le_bytes(*attack),
            attack_kind,
            melee_armour: i16::from_le_bytes(*melee_armour),
            pierce_armour: u16::from_le_bytes(*pierce_armour),
            attack_period_centiseconds: u32::from_le_bytes(*period),
            speed_hundredths: (speed != u32::MAX).then_some(speed),
            range: stats[17],
            min_range: stats[18],
            los: stats[19],
            training,
        };
        let training_sites = self.list(64, |input| {
            Some((BuildingKind::from_code(input.u8()?)?, input.tech()?))
        })?;
        Some((
            kind,
            NativeBrowserUnit {
                native_id,
                name,
                age,
                combat,
                training_sites,
                required: self.tech()?,
                counted_prerequisites: self.requirement()?,
                superseded_by: u128::from_le_bytes(self.array()?),
                stat_effects: self.stat_effects()?,
            },
        ))
    }

    fn stat_effects(&mut self) -> Option<Vec<u8>> {
        let count = self.u16()?;
        (count <= 128).then_some(())?;
        Some(self.take(usize::from(count) * 6)?.to_vec())
    }

    fn building(&mut self) -> Option<(BuildingKind, NativeBrowserBuilding)> {
        let kind = BuildingKind::from_code(self.u8()?).filter(|kind| kind.is_imported())?;
        let [width, depth, flags] = self.array()?;
        if flags > 63 || !(1..=8).contains(&width) || !(1..=8).contains(&depth) {
            return None;
        }
        Some((
            kind,
            NativeBrowserBuilding {
                native_id: self.u16()?,
                name: self.name()?,
                age: self.age()?,
                cost: self.stock()?,
                footprint: [width, depth],
                hp: self.u16()?,
                required: self.tech()?,
                population_support: self.u16()?,
                shoreline: flags & 1 != 0,
                attacks: flags & 2 != 0,
                accepts: [4, 8, 16, 32].map(|bit| flags & bit != 0),
            },
        ))
    }

    fn research(&mut self) -> Option<(Tech, NativeBrowserResearch)> {
        let tech = Tech::from_code(self.u8()?).filter(|tech| tech.is_imported())?;
        Some((
            tech,
            NativeBrowserResearch {
                native_id: self.u16()?,
                name: self.name()?,
            },
        ))
    }

    fn button(&mut self) -> Option<(Tech, u8)> {
        Some((Tech::from_code(self.u8()?)?, self.u8()?))
    }

    fn price_effect(&mut self) -> Option<NativePriceEffect> {
        let [tech, resource, mode] = self.array()?;
        let resource = match resource {
            0 => Some(ResourceKind::Food),
            1 => Some(ResourceKind::Wood),
            2 => Some(ResourceKind::Gold),
            3 => Some(ResourceKind::Stone),
            255 => None,
            _ => return None,
        };
        let amount = i32::from_le_bytes(self.array()?);
        let change = match mode {
            0 => NativeStatChange::Set(amount),
            1 => NativeStatChange::Add(amount),
            2 => NativeStatChange::Multiply(amount),
            _ => return None,
        };
        let effect = NativePriceEffect {
            tech: Tech::from_code(tech)?,
            resource,
            change,
        };
        effect.valid().then_some(effect)
    }

    fn price_row(&mut self) -> Option<(PriceTarget, Vec<NativePriceEffect>)> {
        let group = self.u8()?;
        let target = match group {
            0 => PriceTarget::Unit(UnitKind::from_code(self.u16()?)?),
            1 => PriceTarget::Building(BuildingKind::from_code(self.u8()?)?),
            _ => return None,
        };
        // Each effect has three tags and a four-byte operand.
        let effects = self.list(self.0.len() / 7, Self::price_effect)?;
        (!effects.is_empty()).then_some((target, effects))
    }

    fn civilisation(&mut self) -> Option<(u16, NativeBrowserSeat)> {
        let id = self.u16()?;
        let units = self.keyed(256, Input::unit)?;
        let buildings = self.keyed(256, Input::building)?;
        let research = self.keyed(128, Input::research)?;
        let automatic = self.list(256, |input| {
            let from = UnitKind::from_code(input.u16()?)?;
            Some((from, input.requirement()??))
        })?;
        let research_cost_factors = match self.u8()? {
            0 => None,
            1 => {
                let bytes = self.array::<16>()?;
                let words = bytes.as_chunks::<4>().0;
                Some(std::array::from_fn(|index| {
                    u32::from_le_bytes(words[index])
                }))
            }
            _ => return None,
        };
        let mut by_target = std::collections::BTreeMap::new();
        by_target.extend(self.keyed(512, Input::price_row)?);
        let prices = NativePrices {
            by_target,
            research_cost_factors,
        };
        Some((
            id,
            NativeBrowserSeat {
                units,
                buildings,
                research,
                automatic,
                price_technologies: prices.technologies(),
                prices,
            },
        ))
    }
}

pub(super) fn decode(bytes: &[u8]) -> Option<NativeBrowserContent> {
    let mut input = Input(bytes);
    let content = NativeBrowserContent {
        owner: input.u16()?,
        seats: input.keyed(1024, |input| Some((PlayerId(input.u16()?), input.u16()?)))?,
        civilisations: input.keyed(128, Input::civilisation)?,
        buttons: input.keyed(Tech::CODE_COUNT, Input::button)?,
    };
    (input.0.is_empty() && content.owner().is_some()).then_some(content)
}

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
        self.list(&row.training_sites, |output, &(site, required)| {
            output.u8(site as u8);
            output.tech(required);
        });
        self.tech(row.required);
        self.requirement(row.counted_prerequisites);
        self.0.extend(row.superseded_by.to_le_bytes());
        self.u16((row.stat_effects.len() / 6) as u16);
        self.0.extend_from_slice(&row.stat_effects);
    }

    fn building(&mut self, &(kind, ref row): &(BuildingKind, NativeBrowserBuilding)) {
        self.u8(kind as u8);
        self.0.extend(row.footprint);
        let [food, wood, gold, stone] = row.accepts;
        let flags = [row.shoreline, row.attacks, food, wood, gold, stone];
        let bits = flags.iter().enumerate();
        self.u8(bits.fold(0, |all, (bit, &set)| all | u8::from(set) << bit));
        self.u16(row.native_id);
        self.name(&row.name);
        self.u8(row.age as u8);
        self.stock(row.cost);
        self.u16(row.hp);
        self.tech(row.required);
        self.u16(row.population_support);
    }

    fn research(&mut self, &(tech, ref row): &(Tech, NativeBrowserResearch)) {
        self.u8(tech as u8);
        self.u16(row.native_id);
        self.name(&row.name);
    }

    fn civilisation(&mut self, &(id, ref seat): &(u16, NativeBrowserSeat)) {
        self.u16(id);
        self.list(&seat.units, Output::unit);
        self.list(&seat.buildings, Output::building);
        self.list(&seat.research, Output::research);
        self.list(&seat.automatic, |output, &(kind, requirement)| {
            output.u16(kind as u16);
            output.requirement(Some(requirement));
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
