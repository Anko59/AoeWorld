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

    fn effect(&mut self) -> Option<String> {
        let n = usize::from(self.u16()?);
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
        let kind = UnitKind::from_code(self.u16()?)?;
        let native_id = self.u16()?;
        let name = self.name()?;
        let unit_class = i16::from_le_bytes(self.array()?);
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
        let training_sites = self.list(16, |input| {
            let building = BuildingKind::from_code(input.u8()?)?;
            let required = input.tech()?;
            let seconds = u32::from_le_bytes(input.array()?);
            Some((
                TrainingSite {
                    building,
                    required,
                    seconds,
                },
                input.u8()?,
            ))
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
                unit_class,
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
        let kind = BuildingKind::from_code(self.u8()?)?;
        let [width, depth, flags] = self.array()?;
        if flags > 127 || !(1..=8).contains(&width) || !(1..=8).contains(&depth) {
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
                buildable: flags & 64 != 0,
                accepts: std::array::from_fn(|i| flags & (4 << i) != 0),
                button: self.u8()?,
                garrison: Some(self.u8()?).filter(|n| *n <= kind.garrison_capacity())?,
                attack: if flags & 2 != 0 {
                    Some(crate::BuildingAttack {
                        attack: self.u16()?,
                        kind: *[DamageKind::Melee, DamageKind::Pierce]
                            .get(usize::from(self.u8()?))?,
                        min_range: self.u8()?,
                        range: self.u8()?,
                        period_centiseconds: u32::from_le_bytes(self.array()?),
                    })
                } else {
                    None
                },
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
                effect: self.effect()?,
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
        let builtin_lines = match self.u8()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let units = self.keyed(UnitKind::COUNT, Input::unit)?;
        let buildings = self.keyed(256, Input::building)?;
        let research = self.keyed(128, Input::research)?;
        let replacements = self.list(UnitKind::COUNT * 2, |input| {
            let from = UnitKind::from_code(input.u16()?)?;
            let to = UnitKind::from_code(input.u16()?)?;
            Some(TriggeredUpgrade {
                upgrade: UnitUpgrade { from, to },
                requirement: input.requirement()??,
            })
        })?;
        if !TriggeredUpgrade::acyclic(replacements.iter().copied(), builtin_lines) {
            return None;
        }
        let building_upgrades = self.list(BuildingKind::CODES.len(), |input| {
            Some(crate::civilisation::BuildingUpgrade {
                from: BuildingKind::from_code(input.u8()?)?,
                to: BuildingKind::from_code(input.u8()?)?,
                tech: Tech::from_code(input.u8()?)?,
            })
        })?;
        if !crate::civilisation::BuildingUpgrade::valid_steps(&building_upgrades) {
            return None;
        }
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
                builtin_lines,
                units,
                buildings,
                research,
                replacements,
                building_upgrades,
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
