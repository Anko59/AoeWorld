//! Assemble the seat's menu once, when the two bounded assets arrive. Every
//! caller below this boundary sees only rows keyed by full-width command code.
use super::{BrowserBuilding, BrowserContent, BrowserUnit};
use crate::civilisation::{NativeBrowserContent, NativeBrowserSeat};
use crate::{BuildingKind, UnitKind};

impl BrowserContent {
    /// Decode both responses for one seat before publishing either half.
    pub fn decode_seat(
        rules: &[u8],
        native: &[u8],
    ) -> Result<(Self, NativeBrowserContent), &'static str> {
        let (words, tail) = rules.as_chunks::<4>();
        if words.len() > 8192 || !tail.is_empty() {
            return Err("invalid catalogue lengths");
        }
        let words = words
            .iter()
            .copied()
            .map(i32::from_le_bytes)
            .collect::<Vec<_>>();
        let native = NativeBrowserContent::decode(native)?;
        let menu = BrowserContent::decode(&words)?.bind(native.owner().ok_or("unknown seat")?);
        Ok((menu, native))
    }

    pub fn unit(&self, kind: UnitKind) -> Option<&BrowserUnit> {
        if let Some(row) = self
            .units
            .get(kind as usize)
            .filter(|row| row.combat.kind == kind)
        {
            return Some(row);
        }
        self.units
            .binary_search_by_key(&kind, |unit| unit.combat.kind)
            .ok()
            .map(|index| &self.units[index])
    }

    pub fn building(&self, kind: BuildingKind) -> Option<&BrowserBuilding> {
        self.buildings
            .binary_search_by_key(&(kind as u8), |row| row.kind)
            .ok()
            .map(|index| &self.buildings[index])
    }

    /// A captured or observed building may be known only to another seat.
    pub fn observed_building(
        &self,
        kind: BuildingKind,
        roster: Option<&NativeBrowserContent>,
    ) -> BrowserBuilding {
        if let Some(row) = self.building(kind) {
            return *row;
        }
        if let Some(row) = roster.and_then(|catalogue| {
            catalogue
                .civilisations()
                .find_map(|seat| seat.building(kind))
        }) {
            let mut observed = BrowserBuilding::from_catalogue(kind, row);
            observed.buildable = false;
            return observed;
        }
        let base = crate::BuildingRules::unbound(kind);
        BrowserBuilding {
            kind: kind as u8,
            cost: base.cost,
            side: base.side,
            depth: base.depth,
            age: base.age as u8,
            buildable: false,
            requires: None,
            trainable: [0; super::WORDS],
            required_tech: None,
            shoreline: false,
            garrison: 0,
            attack: None,
            accepts: base.accepts,
            button: 0,
            blocks: base.blocks,
            max_hp: base.max_hp,
            population_support: base.population_support,
        }
    }

    pub fn current_building(&self, kind: BuildingKind, researched: u128) -> BuildingKind {
        crate::civilisation::BuildingUpgrade::resolve(kind, researched, &self.building_upgrades)
    }

    pub fn training_kinds(&self) -> impl Iterator<Item = UnitKind> + '_ {
        self.units
            .iter()
            .filter(|row| !row.sites.is_empty())
            .map(|row| row.combat.kind)
    }

    /// Both menus show only the active rank, including counted unlocks.
    pub fn offered(&self, site: BuildingKind, kind: UnitKind, researched: u128) -> bool {
        self.unit(kind)
            .is_some_and(|row| row.trainable_at(site, researched))
            && self.current(kind, researched) == kind
    }

    pub fn current(&self, kind: UnitKind, researched: u128) -> UnitKind {
        let steps = self.replacements.iter().copied();
        let kind = crate::civilisation::order_source(kind, researched, steps.clone(), |k| {
            self.unit(k).map_or(0, |r| {
                r.requires_tech.map_or(0, |t| 1u128 << t) | r.counted.map_or(0, |n| n.technologies)
            })
        });
        crate::civilisation::resolve(kind, researched, steps)
    }

    /// The common starting kind of a production line, including an alternate
    /// producer that supplies a different actor of the same line.
    pub fn line(&self, kind: UnitKind) -> UnitKind {
        self.unit(kind).map_or(kind, |row| row.line)
    }

    pub(super) fn set_lines(&mut self, roots: &[UnitKind; UnitKind::COUNT]) {
        for row in &mut self.units {
            row.line = roots[row.combat.kind as usize];
        }
    }

    pub fn bind(mut self, seat: &NativeBrowserSeat) -> Self {
        self.replacements.clone_from(&seat.replacements);
        self.building_upgrades.clone_from(&seat.building_upgrades);
        self.building_techs = crate::civilisation::BuildingUpgrade::mask(&seat.building_upgrades);
        // Discard the provisional default card positions before allocating
        // places with the installed data and its additional producers.
        for building in &mut self.buildings {
            building.button = 0;
        }
        for unit in &mut self.units {
            unit.buttons.clear();
        }
        for (kind, row) in &seat.buildings {
            let mut building = BrowserBuilding::from_catalogue(*kind, row);
            if let Some(site) = self.buildings.iter_mut().find(|r| r.kind == *kind as u8) {
                building.trainable = site.trainable;
                building.requires = site.requires;
                building.blocks = site.blocks;
                *site = building;
            } else {
                self.buildings.push(building);
            }
        }
        for &(kind, ref row) in &seat.units {
            let code = kind as usize;
            for site in &mut self.buildings {
                site.trainable[code / 64] &= !(1 << (code % 64));
            }
            for &(location, _) in &row.training_sites {
                if let Some(site) = self
                    .buildings
                    .iter_mut()
                    .find(|r| r.kind == location.building as u8)
                {
                    site.trainable[code / 64] |= 1 << (code % 64);
                }
            }
            let entry = BrowserUnit {
                combat: row.combat,
                age: row.age as u8,
                requires_tech: row.required.map(|tech| tech as u8),
                counted: row.counted_prerequisites,
                sites: row.training_sites.iter().map(|r| r.0).collect(),
                class: kind.class(Some(row.unit_class)),
                line: kind,
                buttons: row
                    .training_sites
                    .iter()
                    .map(|r| (r.0.building, r.1))
                    .collect(),
            };
            if let Some(item) = self.units.get_mut(code).filter(|r| r.combat.kind == kind) {
                *item = entry;
            } else {
                self.units.push(entry);
            }
        }
        self.set_lines(&seat.production_lines());
        self.set_places();
        self
    }
}

impl BrowserUnit {
    pub fn trainable_at(&self, site: BuildingKind, researched: u128) -> bool {
        self.sites.iter().any(|location| {
            location.building == site
                && location
                    .required
                    .is_none_or(|tech| researched & tech.bit() != 0)
        }) && self
            .requires_tech
            .is_none_or(|code| researched & (1_u128 << code) != 0)
            && self
                .counted
                .is_none_or(|condition| condition.met(researched))
    }
}

impl super::BrowserContent {
    /// Follow remaining dependencies through to a real effect, including
    /// hidden promotions. A cycle of empty cards is not itself an outcome.
    pub fn redundant_research(&self, card: &super::BrowserTech, chosen: u128) -> bool {
        if !card.prerequisite_only {
            return false;
        }
        let bit = 1_u128 << card.tech;
        let contributes = |need: crate::civilisation::ResearchPrerequisites| {
            need.technologies & bit != 0 && !need.met(chosen)
        };
        !self
            .replacements
            .iter()
            .any(|step| contributes(step.requirement))
            && !self
                .units
                .iter()
                .any(|unit| unit.counted.is_some_and(contributes))
            && !self.techs.iter().any(|other| {
                other.available
                    && (chosen | bit) & (1_u128 << other.tech) == 0
                    && other.excludes & (chosen | bit) == 0
                    && other.counted_prerequisites.is_some_and(contributes)
                    && !self.redundant_research(other, chosen | bit)
            })
    }
}
