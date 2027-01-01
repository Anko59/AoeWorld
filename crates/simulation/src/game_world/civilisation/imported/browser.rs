use super::*;
use crate::Stockpile;
use crate::civilisation::{
    CivilisationRules, NativePriceEffect, NativePrices, PriceTarget, ResearchPrerequisites,
};
use aoe_core::PlayerId;
use std::collections::BTreeMap;

mod codec;
mod encode;
#[cfg(test)]
mod tests;

/// Presentation metadata projected from the active world's saved rules.
#[derive(Debug)]
pub struct NativeBrowserContent {
    owner: u16,
    seats: Vec<(PlayerId, u16)>,
    civilisations: Vec<(u16, NativeBrowserSeat)>,
    /// The DE card button of the owner's technologies, built in or imported.
    buttons: Vec<(Tech, u8)>,
}

#[derive(Debug)]
pub struct NativeBrowserSeat {
    pub units: Vec<(UnitKind, NativeBrowserUnit)>,
    pub buildings: Vec<(BuildingKind, NativeBrowserBuilding)>,
    pub research: Vec<(Tech, NativeBrowserResearch)>,
    pub replacements: Vec<TriggeredUpgrade>,
    pub building_upgrades: Vec<crate::civilisation::BuildingUpgrade>,
    prices: NativePrices,
    price_technologies: u128,
}

#[derive(Debug)]
pub struct NativeBrowserUnit {
    pub native_id: u16,
    pub name: String,
    pub age: Age,
    pub combat: UnitCombat,
    pub training_sites: Vec<(TrainingSite, u8)>,
    pub required: Option<Tech>,
    pub counted_prerequisites: Option<ResearchPrerequisites>,
    pub unit_class: i16,
    // Seven tech bits and a set flag, then two display slot bits and a multiply
    // flag, followed by a signed operand.
    stat_effects: Vec<u8>,
}

#[derive(Debug)]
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
    pub garrison: u8,
    pub buildable: bool,
    pub attack: Option<crate::BuildingAttack>,
    pub accepts: [bool; 4],
    pub button: u8,
}

/// What an imported technology is called and drawn with. Its site, age, price
/// and requirement are a row of `BrowserContent::techs`, like any technology's.
#[derive(Debug)]
pub struct NativeBrowserResearch {
    pub native_id: u16,
    pub name: String,
    /// `CivilisationRules::research_effect`, for the card's tooltip.
    pub effect: String,
}

fn lookup<K: Copy + Ord, V>(entries: &[(K, V)], key: K) -> Option<&V> {
    let index = entries.binary_search_by_key(&key, |row| row.0).ok()?;
    Some(&entries[index].1)
}

impl NativeBrowserContent {
    #[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
    pub(crate) fn standard() -> Self {
        let rules = CivilisationRules::public();
        Self {
            owner: rules.id(),
            seats: Vec::new(),
            civilisations: vec![(rules.id(), NativeBrowserSeat::project(rules))],
            buttons: Vec::new(),
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        codec::decode(bytes).ok_or("invalid native presentation")
    }

    pub fn encode(&self) -> Vec<u8> {
        encode::encode(self)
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
        // The bundled roster shares one seat across all players.
        if self.seats.is_empty() {
            return self.owner();
        }
        lookup(&self.civilisations, self.player_civilisation(player)?)
    }

    /// A portrait does not override an age- and facing-specific scene actor.
    pub fn building_actor(&self, player: PlayerId, kind: BuildingKind) -> Option<u16> {
        if kind.identity().is_some() {
            return None;
        }
        Some(self.building(player, kind)?.native_id)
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

    pub fn any_class(&self, kind: UnitKind) -> Option<i16> {
        self.civilisations
            .iter()
            .find_map(|(_, seat)| seat.unit(kind).map(|row| row.unit_class))
    }

    pub fn unit(&self, player: PlayerId, kind: UnitKind) -> Option<&NativeBrowserUnit> {
        self.player(player)
            .and_then(|rules| rules.unit(kind))
            .or_else(|| self.civilisations().find_map(|rules| rules.unit(kind)))
    }
}

impl NativeBrowserSeat {
    pub fn unit_identity(seat: Option<&Self>, kind: UnitKind) -> Option<(&str, Option<u16>)> {
        seat.and_then(|rules| rules.unit(kind))
            .map(|row| (row.name.as_str(), Some(row.native_id)))
            .or_else(|| {
                let (name, portrait, _) = aoe_core::unit_roster!(entry kind)?;
                Some((name, portrait))
            })
    }

    pub fn building_identity(
        seat: Option<&Self>,
        kind: BuildingKind,
    ) -> Option<(&str, Option<u16>)> {
        seat.and_then(|rules| rules.building(kind))
            .map(|row| (row.name.as_str(), Some(row.native_id)))
            .or_else(|| kind.identity())
    }

    pub(crate) fn production_lines(&self) -> [UnitKind; UnitKind::COUNT] {
        let families = super::catalogue::castle_families(
            self.units
                .iter()
                .filter(|(_, row)| !row.training_sites.is_empty())
                .map(|(kind, row)| {
                    let castle = row
                        .training_sites
                        .iter()
                        .any(|(site, _)| site.building == BuildingKind::Castle);
                    (*kind, row.name.as_str(), row.age, castle)
                }),
        );
        super::line_roots(self.replacements.iter().copied(), families)
    }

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
        Self {
            units: Catalogue(Some(rules))
                .units()
                .filter_map(|row| {
                    let kind = row.kind;
                    let class = row.dat_class?;
                    Some((
                        kind,
                        NativeBrowserUnit {
                            native_id: row.portrait?,
                            name: row.name.to_owned(),
                            age: row.age,
                            combat: *row.combat,
                            stat_effects: display_effects(&row),
                            training_sites: row
                                .sites
                                .iter()
                                .map(|&site| {
                                    let button = row
                                        .buttons
                                        .iter()
                                        .find(|row| row.0 == site.building)
                                        .map_or(0, |row| row.1);
                                    (site, button)
                                })
                                .collect(),
                            required: row.required,
                            counted_prerequisites: row.counted,
                            unit_class: class,
                        },
                    ))
                })
                .collect(),
            buildings: Catalogue(Some(rules))
                .buildings()
                .filter(|row| {
                    rules.building_binding(row.kind).is_some()
                        || rules.imported_building(row.kind).is_some()
                })
                .filter_map(|row| {
                    Some((
                        row.kind,
                        NativeBrowserBuilding {
                            native_id: row.portrait?,
                            name: row.name.to_owned(),
                            age: row.age,
                            cost: row.cost,
                            footprint: row.footprint.map(|n| n as u8),
                            hp: row.hp,
                            required: row.required,
                            population_support: row.population_support,
                            shoreline: row.shoreline,
                            garrison: row.garrison,
                            buildable: row.buildable,
                            attack: row.attack,
                            accepts: row.accepts,
                            button: row.button,
                        },
                    ))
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
                            effect: rules.research_effect(tech),
                        },
                    )
                })
                .collect(),
            replacements: rules.replacements().collect(),
            building_upgrades: rules.building_upgrades().to_vec(),
            prices: rules.prices().clone(),
            price_technologies: rules.prices().technologies(),
        }
    }
}

impl NativeBrowserSeat {
    fn owner_cards(&mut self, rules: &CivilisationRules) {
        for &(tech, native_id) in crate::civilisations::bindings::TECHS {
            if rules.tech_available(tech)
                && let Some(card) = rules.card(tech)
            {
                let effect = crate::game_world::research::content::tooltips::tooltip(&card, rules);
                self.research.push((
                    tech,
                    NativeBrowserResearch {
                        native_id,
                        name: format!("{tech:?}"),
                        effect,
                    },
                ));
            }
        }
        self.research.sort_by_key(|row| row.0);
    }
}

impl crate::GameWorld {
    pub fn native_browser_content(&self, owner: PlayerId) -> Option<NativeBrowserContent> {
        let rules = self.civilisation_rules(owner)?;
        let owner = rules.id();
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
        civilisations.get_mut(&owner)?.owner_cards(rules);
        Some(NativeBrowserContent {
            owner,
            seats,
            civilisations: civilisations.into_iter().collect(),
            buttons: Vec::new(),
        })
    }
}

fn display_effects(row: &UnitEntry<'_>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for effect in row.effects {
        let Some(slot) = effects::display_slot(effect.stat, row.combat.attack_kind, row.range_stat)
        else {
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
