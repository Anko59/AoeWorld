//! Runtime presentation data projected from the authoritative simulation tables.
use crate::civilisation::ResearchPrerequisites;
use crate::{Stockpile, UnitCombat, UnitCost, UnitKind, UnitTraining};

const MAGIC: i32 = 0x414f4544;
const BUILDING_WORDS: usize = 16;
const TECH_WORDS: usize = 18;
const UNIT_WORDS: usize = 22;

#[derive(Clone, Copy, Debug)]
pub struct BrowserBuilding {
    pub kind: u8,
    pub cost: Stockpile,
    pub side: i32,
    pub depth: i32,
    pub age: u8,
    pub buildable: bool,
    pub requires: Option<u8>,
    trainable: u128,
    pub blocks: bool,
    pub max_hp: u16,
    pub population_support: u16,
}
impl BrowserBuilding {
    pub fn imported(
        kind: crate::BuildingKind,
        row: &crate::civilisation::NativeBrowserBuilding,
    ) -> Self {
        Self {
            kind: kind as u8,
            cost: row.cost,
            side: i32::from(row.footprint[0]),
            depth: i32::from(row.footprint[1]),
            age: row.age as u8,
            buildable: true,
            requires: None,
            trainable: 0,
            blocks: true,
            max_hp: row.hp,
            population_support: row.population_support,
        }
    }

    pub fn trains(&self, kind: u16) -> bool {
        self.trainable
            .checked_shr(u32::from(kind))
            .is_some_and(|bits| bits & 1 != 0)
    }
}

#[derive(Debug)]
pub struct BrowserTech {
    pub tech: u8,
    pub building: u8,
    pub age: u8,
    pub cost: Stockpile,
    pub requires_tech: Option<u8>,
    pub building_kinds: u32,
    pub building_count: u8,
    pub seconds: u32,
    pub capacity_permyriad: u32,
    pub available: bool,
    pub counted_prerequisites: Option<ResearchPrerequisites>,
}

#[derive(Debug)]
pub struct BrowserUnit {
    pub combat: UnitCombat,
    pub age: u8,
    pub requires_tech: Option<u8>,
    upgrades: u128,
}
impl BrowserUnit {
    pub fn superseded(&self, researched: u128) -> bool {
        self.upgrades & researched != 0
    }
}

/// One current, bounded numeric asset. No filesystem, browser, or game state.
/// It is generated natively; production WASM only retains the decoder and data
/// loaded at startup. Counts/row identities reject stale or partial assets.
///
/// `techs` is the one list of the seat's technologies: every built-in one in
/// `Tech` order, then the civilisation's imported ones by code.
#[derive(Debug)]
pub struct BrowserContent {
    pub buildings: Vec<BrowserBuilding>,
    pub techs: Vec<BrowserTech>,
    pub units: Vec<BrowserUnit>,
}

fn cost(row: &[i32]) -> Stockpile {
    Stockpile {
        food: row[0] as u32,
        wood: row[1] as u32,
        gold: row[2] as u32,
        stone: row[3] as u32,
    }
}
fn optional(value: i32) -> Option<u8> {
    (value > 0).then_some(value.wrapping_sub(1) as u8)
}

impl BrowserContent {
    pub fn decode(data: &[i32]) -> Result<Self, &'static str> {
        let buildings = crate::BUILDING_RULES.len();
        let units = UnitKind::ALL.len();
        let codes = crate::Tech::CODE_COUNT;
        let techs = data
            .get(2)
            .and_then(|&count| usize::try_from(count).ok())
            .filter(|count| (crate::TECH_RULES.len()..=codes).contains(count))
            .ok_or("invalid game content header")?;
        let length = 4 + buildings * BUILDING_WORDS + techs * TECH_WORDS + units * UNIT_WORDS;
        if data.len() != length || data[..2] != [MAGIC, buildings as i32] || data[3] != units as i32
        {
            return Err("invalid game content header");
        }
        // Bound every word before constructing records. Melee armour, the
        // absent-speed sentinel and upgrade masks can be signed.
        for (index, &word) in data[4..].iter().enumerate() {
            let unit_start = buildings * BUILDING_WORDS + techs * TECH_WORDS;
            let building = index < buildings * BUILDING_WORDS;
            let tech_mask = !building
                && index < unit_start
                && (index - buildings * BUILDING_WORDS) % TECH_WORDS >= 14;
            let signed = tech_mask
                || (index >= unit_start
                    && matches!((index - unit_start) % UNIT_WORDS, 4 | 7 | 18..=21));
            let training_low = building && matches!(index % BUILDING_WORDS, 10 | 11);
            let training_high = building && index % BUILDING_WORDS == 12;
            // The high upgrade-mask word carries technology bits 32..63.
            let upgrades_high = index >= unit_start && (index - unit_start) % UNIT_WORDS == 19;
            let valid = if upgrades_high {
                word >= 0
            } else if training_high {
                word >= 0 && word < (1 << (units - 64))
            } else if training_low {
                true
            } else {
                signed || (0..=1_000_000).contains(&word)
            };
            if !valid {
                return Err("invalid game content word");
            }
        }
        let mut offset = 4;
        let mut result = Self {
            buildings: Vec::with_capacity(buildings),
            techs: Vec::with_capacity(techs),
            units: Vec::with_capacity(units),
        };
        for kind in 0..buildings {
            let r = &data[offset..offset + BUILDING_WORDS];
            offset += BUILDING_WORDS;
            if r[0] != kind as i32
                || !(1..=8).contains(&r[5])
                || !(1..=8).contains(&r[6])
                || r[7] > 3
                || r[8] > 1
                || r[9] > buildings as i32
                || r[12] >= 1 << (units - 64)
                || r[13] > 1
                || r[14] > 65535
                || r[15] > 65535
            {
                return Err("invalid game content building");
            }
            result.buildings.push(BrowserBuilding {
                kind: r[0] as u8,
                cost: cost(&r[1..5]),
                side: r[5],
                depth: r[6],
                age: r[7] as u8,
                buildable: r[8] != 0,
                requires: optional(r[9]),
                trainable: u128::from(r[10] as u32)
                    | (u128::from(r[11] as u32) << 32)
                    | (u128::from(r[12] as u32) << 64),
                blocks: r[13] != 0,
                max_hp: r[14] as u16,
                population_support: r[15] as u16,
            });
        }
        for index in 0..techs {
            let r = &data[offset..offset + TECH_WORDS];
            offset += TECH_WORDS;
            // Built-in rows sit at their code; imported ones follow in order.
            let expected = if index < crate::TECH_RULES.len() {
                r[0] == index as i32
            } else {
                result
                    .techs
                    .last()
                    .is_some_and(|last| r[0] > i32::from(last.tech) && r[0] < codes as i32)
            };
            let site = u8::try_from(r[1])
                .ok()
                .and_then(crate::BuildingKind::from_code);
            if !expected
                || site.is_none()
                || r[2] > 3
                || r[7] > codes as i32
                || r[8] >= 1 << buildings
                || r[9] > buildings as i32
                || r[12] > 1
                || r[13] > codes as i32
            {
                return Err("invalid game content technology");
            }
            let technologies = r[14..18]
                .iter()
                .enumerate()
                .fold(0_u128, |mask, (i, &word)| {
                    mask | (u128::from(word as u32) << (32 * i))
                });
            if r[13] as u32 > technologies.count_ones() || technologies >> codes != 0 {
                return Err("invalid game content research requirements");
            }
            result.techs.push(BrowserTech {
                tech: r[0] as u8,
                building: r[1] as u8,
                age: r[2] as u8,
                cost: cost(&r[3..7]),
                requires_tech: optional(r[7]),
                building_kinds: r[8] as u32,
                building_count: r[9] as u8,
                seconds: r[10] as u32,
                capacity_permyriad: r[11] as u32,
                available: r[12] != 0,
                counted_prerequisites: (r[13] > 0).then_some(ResearchPrerequisites {
                    technologies,
                    required: r[13] as u8,
                }),
            });
        }
        for kind in UnitKind::ALL {
            let r = &data[offset..offset + UNIT_WORDS];
            offset += UNIT_WORDS;
            if r[0] != kind as i32
                || r[1] > 65535
                || r[2] > 65535
                || r[3] > 1
                || !(-32768..=32767).contains(&r[4])
                || r[5] > 65535
                || !(-1..=1_000_000).contains(&r[7])
                || r[8] > 255
                || r[9] > 255
                || r[10] > 255
                || r[16] > 3
                || r[17] > crate::TECH_RULES.len() as i32
            {
                return Err("invalid game content unit");
            }
            let upgrades = (0..4).fold(0_u128, |m, i| m | u128::from(r[18 + i] as u32) << (32 * i));
            if upgrades >> crate::TECH_RULES.len() != 0 {
                return Err("invalid game content unit");
            }
            let c = cost(&r[11..15]);
            result.units.push(BrowserUnit {
                combat: UnitCombat {
                    kind,
                    hp: r[1] as u16,
                    attack: r[2] as u16,
                    attack_kind: if r[3] == 0 {
                        crate::DamageKind::Melee
                    } else {
                        crate::DamageKind::Pierce
                    },
                    melee_armour: r[4] as i16,
                    pierce_armour: r[5] as u16,
                    attack_period_centiseconds: r[6] as u32,
                    speed_hundredths: u32::try_from(r[7]).ok(),
                    range: r[8] as u8,
                    min_range: r[9] as u8,
                    los: r[10] as u8,
                    training: (r[15] != 0).then_some(UnitTraining {
                        cost: UnitCost {
                            food: c.food,
                            wood: c.wood,
                            gold: c.gold,
                            stone: c.stone,
                        },
                        seconds: r[15] as u32,
                    }),
                },
                age: r[16] as u8,
                requires_tech: optional(r[17]),
                upgrades,
            });
        }
        Ok(result)
    }

    pub fn villager_capacity(&self, researched: u128) -> u16 {
        self.techs
            .iter()
            .filter(|r| researched & (1 << r.tech) != 0 && r.capacity_permyriad > 0)
            .fold(10_000_u32, |total, r| {
                total.saturating_mul(r.capacity_permyriad) / 10_000
            })
            .saturating_mul(u32::from(crate::VILLAGE_RULES.villager_capacity))
            .div_ceil(10_000) as u16
    }
}

#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
mod source;
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use source::{browser_content, browser_content_for};
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
mod tooltips;
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use tooltips::browser_research_tooltips;

#[cfg(test)]
mod tests;
