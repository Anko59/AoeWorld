//! Runtime presentation data projected from the authoritative simulation tables.
use crate::civilisation::{ResearchPrerequisites, TrainingSite, TriggeredUpgrade};
mod catalogue;
mod places;
const WORDS: usize = UnitKind::COUNT.div_ceil(64);
use crate::{Stockpile, UnitCombat, UnitCost, UnitKind, UnitTraining};

const PACKED: i32 = 0x414f455a;
const MAGIC: i32 = 0x414f4544;
const BUILDING_WORDS: usize = 16;
const TECH_WORDS: usize = 25;
const UNIT_WORDS: usize = 18;

#[derive(Clone, Copy, Debug)]
pub struct BrowserBuilding {
    pub kind: u8,
    pub cost: Stockpile,
    pub side: i32,
    pub depth: i32,
    pub age: u8,
    pub buildable: bool,
    pub requires: Option<u8>,
    trainable: [u64; WORDS],
    pub required_tech: Option<crate::Tech>,
    pub shoreline: bool,
    pub garrison: u8,
    pub attack: Option<crate::BuildingAttack>,
    pub accepts: [bool; 4],
    pub button: u8,
    pub blocks: bool,
    pub max_hp: u16,
    pub population_support: u16,
}
impl BrowserBuilding {
    fn from_catalogue(
        kind: crate::BuildingKind,
        row: &crate::civilisation::NativeBrowserBuilding,
    ) -> Self {
        Self {
            kind: kind as u8,
            cost: row.cost,
            side: i32::from(row.footprint[0]),
            depth: i32::from(row.footprint[1]),
            age: row.age as u8,
            buildable: row.buildable,
            requires: None,
            trainable: [0; WORDS],
            required_tech: row.required,
            shoreline: row.shoreline,
            garrison: row.garrison,
            attack: row.attack,
            accepts: row.accepts,
            button: row.button,
            blocks: true,
            max_hp: row.hp,
            population_support: row.population_support,
        }
    }

    pub fn trains(&self, kind: u16) -> bool {
        let code = usize::from(kind);
        self.trainable
            .get(code / 64)
            .is_some_and(|bits| bits & (1 << (code % 64)) != 0)
    }

    pub fn has_training(&self) -> bool {
        self.trainable.iter().any(|&word| word != 0)
    }
}

#[derive(Debug)]
pub struct BrowserTech {
    prerequisite_only: bool,
    pub spies_service: bool,
    pub excludes: u128,
    pub tech: u8,
    pub building: u8,
    pub age: u8,
    pub cost: Stockpile,
    pub requires_tech: Option<u8>,
    pub building_kinds: u32,
    pub building_count: u8,
    pub seconds: u32,
    pub capacity_permyriad: u32,
    pub farmer_carry: u16,
    pub fish_carry: u16,
    pub commission: Option<u16>,
    pub available: bool,
    pub counted_prerequisites: Option<ResearchPrerequisites>,
}

#[derive(Debug)]
pub struct BrowserUnit {
    pub combat: UnitCombat,
    pub age: u8,
    pub requires_tech: Option<u8>,
    pub counted: Option<ResearchPrerequisites>,
    pub sites: Vec<TrainingSite>,
    pub class: aoe_core::UnitClass,
    pub line: UnitKind,
    pub buttons: Vec<(crate::BuildingKind, u8)>,
}

/// One current, bounded numeric asset. No filesystem, browser, or game state.
/// It is generated natively; production WASM only retains the decoder and data
/// loaded at startup. Counts/row identities reject stale or partial assets.
///
/// `techs` is the one list of the seat's technologies: every built-in one in
/// `Tech` order, then the civilisation's imported ones by code.
#[derive(Debug)]
pub struct BrowserContent {
    pub roster: Option<crate::civilisation::NativeBrowserContent>,
    pub buildings: Vec<BrowserBuilding>,
    pub techs: Vec<BrowserTech>,
    pub units: Vec<BrowserUnit>,
    pub replacements: Vec<TriggeredUpgrade>,
    building_upgrades: Vec<crate::civilisation::BuildingUpgrade>,
    pub building_techs: u128,
    fishing_base: u16,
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
        if data.first() != Some(&PACKED) {
            return Self::records(data);
        }
        let (header, words) = data.split_at_checked(5).ok_or("short startup header")?;
        let size = usize::try_from(header[4]).map_err(|_| "invalid startup size")?;
        if size > 32768 || words.len() != size {
            return Err("invalid startup size");
        }
        let bytes: Vec<_> = words
            .iter()
            .map(|&word| u8::try_from(word))
            .collect::<Result<_, _>>()
            .map_err(|_| "invalid startup byte")?;
        // One 32 KiB menu followed by at most 64 KiB of roster records.
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes, 96 * 1024)
            .map_err(|_| "invalid compressed startup rules")?;
        let (records, tail) = raw.as_chunks::<4>();
        if !tail.is_empty() {
            return Err("unaligned startup records");
        }
        let mut data = vec![MAGIC, header[1], header[2], header[3]];
        data.extend(records.iter().copied().map(i32::from_le_bytes));
        Self::records(&data)
    }

    fn records(data: &[i32]) -> Result<Self, &'static str> {
        let buildings = crate::BUILDING_RULES.len();
        let units = UnitKind::ALL.len();
        let codes = crate::Tech::CODE_COUNT;
        let techs = data
            .get(2)
            .and_then(|&count| usize::try_from(count).ok())
            .filter(|count| (crate::Tech::ALL.len()..=codes).contains(count))
            .ok_or("invalid game content header")?;
        let length = 4 + buildings * BUILDING_WORDS + techs * TECH_WORDS + units * UNIT_WORDS;
        let (data, tail) = data.split_at_checked(length).ok_or("short game content")?;
        let (&capacity, tail) = tail.split_first().ok_or("missing fishing capacity")?;
        let fishing_base = u16::try_from(capacity)
            .ok()
            .filter(|&n| n > 0)
            .ok_or("invalid fishing capacity")?;
        let (&size, words) = tail.split_first().ok_or("missing roster length")?;
        let size = usize::try_from(size).map_err(|_| "invalid roster size")?;
        if size > 65536 || size.div_ceil(4) != words.len() {
            return Err("invalid roster length");
        }
        if data[..2] != [MAGIC, buildings as i32] || data[3] != units as i32 {
            return Err("invalid game content header");
        }
        // Bound every word before constructing records. Melee armour, the
        // absent-speed sentinel and technology masks can be signed.
        for (index, &word) in data[4..].iter().enumerate() {
            let unit_start = buildings * BUILDING_WORDS + techs * TECH_WORDS;
            let building = index < buildings * BUILDING_WORDS;
            let tech_mask = !building
                && index < unit_start
                && (index - buildings * BUILDING_WORDS) % TECH_WORDS >= 14;
            let signed = tech_mask
                || (index >= unit_start && matches!((index - unit_start) % UNIT_WORDS, 4 | 7));
            let training_low = building && matches!(index % BUILDING_WORDS, 10 | 11);
            let training_high = building && index % BUILDING_WORDS == 12;
            let valid = if training_high {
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
            fishing_base,
            roster: None,
            replacements: Vec::new(),
            building_upgrades: Vec::new(),
            building_techs: crate::civilisation::BuildingUpgrade::mask(&[]),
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
                trainable: {
                    let mut mask = [0; WORDS];
                    mask[0] = u64::from(r[10] as u32) | (u64::from(r[11] as u32) << 32);
                    mask[1] = u64::from(r[12] as u32);
                    mask
                },
                required_tech: None,
                accepts: crate::BUILDING_RULES[r[0] as usize].accepts,
                button: 0,
                shoreline: r[0] == crate::BuildingKind::Dock as i32,
                garrison: crate::BuildingKind::CODES[r[0] as usize].garrison_capacity(),
                attack: crate::building_combat(crate::BuildingKind::CODES[r[0] as usize]).attack,
                blocks: r[13] != 0,
                max_hp: r[14] as u16,
                population_support: r[15] as u16,
            });
        }
        for index in 0..techs {
            let r = &data[offset..offset + TECH_WORDS];
            offset += TECH_WORDS;
            // Built-in rows sit at their code; imported ones follow in order.
            let expected = if index < crate::Tech::ALL.len() {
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
                || r[12] > 7
                || (r[12] & 2 != 0 && r[0] != crate::Tech::Spies as i32)
                || r[13] > codes as i32
            {
                return Err("invalid game content technology");
            }
            let mask = |words: &[i32]| {
                words.iter().enumerate().fold(0_u128, |mask, (i, &word)| {
                    mask | (u128::from(word as u32) << (32 * i))
                })
            };
            let technologies = mask(&r[14..18]);
            let excludes = mask(&r[18..22]);
            if excludes & (1_u128 << r[0]) != 0 || r[13] as u32 > technologies.count_ones() {
                return Err("invalid game content research requirements");
            }
            result.techs.push(BrowserTech {
                prerequisite_only: r[12] & 4 != 0,
                excludes,
                tech: r[0] as u8,
                building: r[1] as u8,
                age: r[2] as u8,
                cost: cost(&r[3..7]),
                requires_tech: optional(r[7]),
                building_kinds: r[8] as u32,
                building_count: r[9] as u8,
                seconds: r[10] as u32,
                capacity_permyriad: r[11] as u32,
                fish_carry: u16::try_from(r[23]).map_err(|_| "invalid fishing capacity")?,
                commission: match r[24] {
                    0 => None,
                    1..=10_001 => Some((r[24] - 1) as u16),
                    _ => return Err("invalid commission"),
                },
                farmer_carry: u16::try_from(r[22]).map_err(|_| "invalid farmer capacity")?,
                available: r[12] & 1 != 0,
                spies_service: r[12] & 2 != 0,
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
                || !(0..=codes as i32).contains(&r[17])
            {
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
                sites: result
                    .buildings
                    .iter()
                    .filter(|site| site.trains(kind as u16))
                    .map(|site| TrainingSite {
                        building: crate::BuildingKind::CODES[site.kind as usize],
                        seconds: r[15] as u32,
                        required: None,
                    })
                    .collect(),
                counted: None,
                class: kind.class(kind.default_class()),
                line: kind,
                buttons: Vec::new(),
            });
        }
        result.set_lines(&crate::civilisation::line_roots(
            result.replacements.iter().copied(),
            [],
        ));
        result.set_places();
        if size != 0 {
            let bytes = words
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<_>>();
            let roster = crate::civilisation::NativeBrowserContent::decode(&bytes[..size])?;
            result = result.bind(roster.owner().ok_or("unknown public catalogue")?);
            result.roster = Some(roster);
        }
        Ok(result)
    }

    pub fn market_rules(&self, researched: u128) -> crate::MarketRules {
        let mut rules = crate::MARKET_RULES;
        let rows = self
            .techs
            .iter()
            .filter(|row| researched & (1 << row.tech) != 0)
            .filter_map(|row| Some((row.tech, row.commission?)));
        if let Some(rate) = super::generic_effects::final_fee(rows, |code| {
            self.techs
                .iter()
                .find(|row| row.tech == code)?
                .counted_prerequisites
        }) {
            rules.commission_permyriad = rate;
        }
        rules
    }

    pub fn fishing_capacity(&self, researched: u128) -> u16 {
        self.techs
            .iter()
            .filter(|row| researched & (1 << row.tech) != 0)
            .fold(self.fishing_base, |n, row| n.saturating_add(row.fish_carry))
    }

    pub fn carry_capacity(&self, researched: u128, farmer: bool) -> u16 {
        let mut factor = 10_000_u64;
        let mut bonus = 0_u16;
        for row in self
            .techs
            .iter()
            .filter(|row| researched & (1 << row.tech) != 0 && row.capacity_permyriad > 0)
        {
            factor = factor.saturating_mul(u64::from(row.capacity_permyriad)) / 10_000;
            if farmer {
                bonus = bonus.saturating_add(row.farmer_carry);
            }
        }
        let scaled = factor
            .saturating_mul(u64::from(crate::VILLAGE_RULES.villager_capacity))
            .div_ceil(10_000);
        (scaled.min(u64::from(u16::MAX)) as u16).saturating_add(bonus)
    }
}

#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
mod source;
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use source::{browser_content, browser_content_for};
pub(crate) mod tooltips;
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use tooltips::browser_research_tooltips;

#[cfg(test)]
mod tests;

impl BrowserContent {
    /// Count all committed choices together, including pending orders.
    pub fn redundant_research(&self, card: &BrowserTech, chosen: u128) -> bool {
        let bit = 1_u128 << card.tech;
        card.prerequisite_only
            && !self.techs.iter().any(|other| {
                other.available
                    && chosen & (1_u128 << other.tech) == 0
                    && other.excludes & (chosen | bit) == 0
                    && other
                        .counted_prerequisites
                        .is_some_and(|need| need.technologies & bit != 0 && !need.met(chosen))
            })
    }
}
