use super::*;
use crate::Stockpile;
use crate::civilisation::{
    CivilisationRules, NativePriceEffect, NativePrices, PriceTarget, ResearchPrerequisites,
};
use aoe_core::PlayerId;
use std::collections::BTreeMap;

mod codec;
#[cfg(test)]
mod tests;

/// Presentation metadata projected from the active world's saved rules.
pub struct NativeBrowserContent {
    owner: u16,
    seats: Vec<(PlayerId, u16)>,
    civilisations: Vec<(u16, NativeBrowserSeat)>,
    /// The DE card button of the owner's technologies, built in or imported.
    buttons: Vec<(Tech, u8)>,
}

pub struct NativeBrowserSeat {
    pub units: Vec<(UnitKind, NativeBrowserUnit)>,
    pub buildings: Vec<(BuildingKind, NativeBrowserBuilding)>,
    pub research: Vec<(Tech, NativeBrowserResearch)>,
    pub automatic: Vec<(UnitKind, ResearchPrerequisites)>,
    prices: NativePrices,
    price_technologies: u128,
}

pub struct NativeBrowserUnit {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub combat: UnitCombat,
    pub training_sites: Vec<(BuildingKind, Option<Tech>)>,
    pub required: Option<Tech>,
    pub counted_prerequisites: Option<ResearchPrerequisites>,
    pub superseded_by: u128,
    // Seven tech bits and a set flag, then two display slot bits and a multiply
    // flag, followed by a signed operand.
    stat_effects: Vec<u8>,
}

pub struct NativeBrowserBuilding {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub cost: Stockpile,
    pub footprint: [u8; 2],
    pub hp: u16,
    pub required: Option<Tech>,
    pub population_support: u16,
    pub shoreline: bool,
    pub attacks: bool,
    /// Loads villagers may bring here, Food/Wood/Gold/Stone order.
    pub accepts: [bool; 4],
}

/// What an imported technology is called and drawn with. Its site, age, price
/// and requirement are a row of `BrowserContent::techs`, like any technology's.
pub struct NativeBrowserResearch {
    pub native_id: u16,
    pub name: String,
}

fn lookup<K: Copy + Ord, V>(entries: &[(K, V)], key: K) -> Option<&V> {
    let index = entries.binary_search_by_key(&key, |row| row.0).ok()?;
    Some(&entries[index].1)
}

impl NativeBrowserContent {
    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        codec::decode(bytes).ok_or("invalid native presentation")
    }

    pub fn encode(&self) -> Vec<u8> {
        codec::encode(self)
    }

    /// The world's saved rules hold no card places; the server adds them
    /// from the installation's catalogue.
    pub fn set_research_buttons(&mut self, mut buttons: Vec<(Tech, u8)>) {
        buttons.sort_unstable_by_key(|row| row.0);
        buttons.dedup_by_key(|row| row.0);
        self.buttons = buttons;
    }

    /// The DE button of the technology with this code, or 0.
    pub fn research_button(&self, code: u8) -> u8 {
        Tech::from_code(code)
            .and_then(|tech| lookup(&self.buttons, tech))
            .copied()
            .unwrap_or(0)
    }

    pub fn owner(&self) -> Option<&NativeBrowserSeat> {
        lookup(&self.civilisations, self.owner)
    }

    pub fn civilisations(&self) -> impl Iterator<Item = &NativeBrowserSeat> {
        self.civilisations.iter().map(|(_, rules)| rules)
    }

    pub fn player_civilisation(&self, player: PlayerId) -> Option<u16> {
        lookup(&self.seats, player).copied()
    }

    fn player(&self, player: PlayerId) -> Option<&NativeBrowserSeat> {
        lookup(&self.civilisations, self.player_civilisation(player)?)
    }

    pub fn building(&self, player: PlayerId, kind: BuildingKind) -> Option<&NativeBrowserBuilding> {
        self.player(player)
            .and_then(|rules| rules.building(kind))
            .or_else(|| self.civilisations().find_map(|rules| rules.building(kind)))
    }

    pub fn unit_combat(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> Option<UnitCombat> {
        let own = self.player(player).and_then(|rules| rules.unit(kind));
        let (row, researched) = match own {
            Some(row) => (row, researched),
            None => (self.unit(player, kind)?, researched & super::BUILT_IN_TECHS),
        };
        let combat = row.combat;
        if researched == 0 || row.stat_effects.is_empty() {
            return Some(combat);
        }
        let mut values = effects::display_values(combat);
        for &[tech, code, a, b, c, d] in row.stat_effects.as_chunks::<6>().0 {
            if researched & (1_u128 << (tech & 127)) == 0 {
                continue;
            }
            let amount = i32::from_le_bytes([a, b, c, d]);
            let change = if code & 4 != 0 {
                NativeStatChange::Multiply(amount)
            } else if tech & 128 != 0 {
                NativeStatChange::Set(amount)
            } else {
                NativeStatChange::Add(amount)
            };
            let slot = usize::from(code & 3);
            values[slot] = change.apply(values[slot]);
        }
        Some(effects::set_display_values(combat, values))
    }

    pub fn unit(&self, player: PlayerId, kind: UnitKind) -> Option<&NativeBrowserUnit> {
        self.player(player)
            .and_then(|rules| rules.unit(kind))
            .or_else(|| self.civilisations().find_map(|rules| rules.unit(kind)))
    }
}

impl NativeBrowserSeat {
    pub fn prices(&self) -> &NativePrices {
        &self.prices
    }

    pub fn price_research(&self, researched: u128) -> u128 {
        self.price_technologies & researched
    }

    pub fn unit(&self, kind: UnitKind) -> Option<&NativeBrowserUnit> {
        lookup(&self.units, kind)
    }

    pub fn building(&self, kind: BuildingKind) -> Option<&NativeBrowserBuilding> {
        lookup(&self.buildings, kind)
    }

    /// The imported technology with this code.
    pub fn technology(&self, code: u8) -> Option<&NativeBrowserResearch> {
        lookup(&self.research, Tech::from_code(code)?)
    }

    fn project(rules: &CivilisationRules) -> Self {
        let mut successors = [0_u128; UnitKind::COUNT];
        for (tech, research) in rules.imported_technologies() {
            for upgrade in &research.upgrades {
                successors[upgrade.from as usize] |= tech.bit();
            }
        }
        Self {
            units: rules
                .imported_units()
                .map(|row| {
                    (
                        row.combat.kind,
                        NativeBrowserUnit {
                            native_id: row.native_id,
                            name: row.name.clone(),
                            age: row.age,
                            combat: row.combat,
                            stat_effects: display_effects(row),
                            training_sites: row
                                .training_sites
                                .iter()
                                .map(|site| (site.building, site.required))
                                .collect(),
                            required: row.required,
                            counted_prerequisites: row.counted_prerequisites,
                            superseded_by: successors[row.combat.kind as usize],
                        },
                    )
                })
                .collect(),
            buildings: rules
                .imported_buildings()
                .map(|(kind, row)| {
                    (
                        kind,
                        NativeBrowserBuilding {
                            native_id: row.native_id,
                            name: row.name.clone(),
                            age: row.age,
                            cost: row.baseline.cost,
                            footprint: row.baseline.footprint,
                            hp: row.baseline.hp,
                            required: row.required,
                            population_support: row.population_support,
                            shoreline: row.shoreline,
                            attacks: row.baseline.attack.is_some(),
                            accepts: row.accepts,
                        },
                    )
                })
                .collect(),
            research: rules
                .imported_technologies()
                .map(|(tech, row)| {
                    (
                        tech,
                        NativeBrowserResearch {
                            native_id: row.native_id,
                            name: row.name.clone(),
                        },
                    )
                })
                .collect(),
            automatic: rules
                .triggered_upgrades()
                .iter()
                .map(|row| (row.upgrade.from, row.requirement))
                .collect(),
            prices: rules.prices().clone(),
            price_technologies: rules.prices().technologies(),
        }
    }
}

impl crate::GameWorld {
    pub fn native_browser_content(&self, owner: PlayerId) -> Option<NativeBrowserContent> {
        let owner = self.civilisation_rules(owner)?.id();
        let mut seats = Vec::new();
        let mut civilisations = BTreeMap::new();
        for (index, seat) in self.economy.civilisations.iter().enumerate() {
            if let Some(seat) = seat {
                let id = seat.rules.id();
                seats.push((PlayerId(index as u16), id));
                civilisations
                    .entry(id)
                    .or_insert_with(|| NativeBrowserSeat::project(&seat.rules));
            }
        }
        Some(NativeBrowserContent {
            owner,
            seats,
            civilisations: civilisations.into_iter().collect(),
            buttons: Vec::new(),
        })
    }
}

fn display_effects(row: &ImportedUnit) -> Vec<u8> {
    let mut bytes = Vec::new();
    for effect in &row.stat_effects {
        let Some(slot) = effects::display_slot(effect.stat, row.combat.attack_kind) else {
            continue;
        };
        let tech = effect.tech as u8;
        let slot = slot as u8;
        let (tech, flags, amount) = match effect.change {
            NativeStatChange::Set(amount) => (tech | 128, slot, amount),
            NativeStatChange::Add(amount) => (tech, slot, amount),
            NativeStatChange::Multiply(amount) => (tech, slot | 4, amount),
        };
        bytes.extend([tech, flags]);
        bytes.extend(amount.to_le_bytes());
    }
    bytes
}
