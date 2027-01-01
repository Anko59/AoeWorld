//! The public production catalogue. Command codes address rows directly. A
//! match without a pack uses the project defaults through the same view.
use crate::civilisation::{CivilisationRules, ResearchPrerequisites, TrainingSite};
use crate::{Age, BuildingKind, Tech, UnitCombat, UnitKind};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct Catalogue<'a>(pub Option<&'a CivilisationRules>);

#[derive(Clone, Copy, Debug)]
pub struct UnitEntry<'a> {
    pub kind: UnitKind,
    pub name: &'a str,
    pub portrait: Option<u16>,
    pub class: aoe_core::UnitClass,
    pub dat_class: Option<i16>,
    pub effects: &'a [super::NativeUnitEffect],
    pub(super) range_stat: super::NativeUnitStat,
    pub combat: &'a UnitCombat,
    pub age: Age,
    pub required: Option<Tech>,
    pub counted: Option<ResearchPrerequisites>,
    pub sites: &'a [TrainingSite],
    pub buttons: &'a [(BuildingKind, u8)],
}

impl UnitEntry<'_> {
    pub fn combat_at(&self, researched: u128) -> UnitCombat {
        super::effects::project_combat(*self.combat, self.effects, researched, self.range_stat)
    }

    pub fn site(&self, building: BuildingKind) -> Option<TrainingSite> {
        let mut site = *self.sites.iter().find(|site| site.building == building)?;
        if self.sites.len() == 1 {
            site.seconds = self.combat.training?.seconds;
        }
        Some(site)
    }

    pub fn unlocked(&self, site: TrainingSite, researched: u128) -> bool {
        self.counted.is_none_or(|req| req.met(researched))
            && [self.required, site.required]
                .into_iter()
                .flatten()
                .all(|tech| researched & tech.bit() != 0)
    }
}

impl<'a> Catalogue<'a> {
    /// One row per bound command, including unavailable cards for the menu.
    /// Its cost is the game's price before discounts (`TechRules::priced`).
    pub fn technology(self, tech: Tech) -> Option<crate::TechRules> {
        self.listed_technology(tech).map(crate::TechRules::priced)
    }

    /// The row with the source's price, which the score still counts.
    pub(crate) fn listed_technology(self, tech: Tech) -> Option<crate::TechRules> {
        if self.0.is_none() {
            return Catalogue(Some(CivilisationRules::public())).listed_technology(tech);
        }
        if let Some(card) = self.0.and_then(|rules| rules.card(tech)) {
            return Some(card);
        }
        let mut row = match crate::TECH_RULES.get(tech as usize) {
            Some(base) => *base,
            None => {
                let card = self.0?.imported_research(tech)?;
                crate::TechRules {
                    spies_service: false,
                    tech,
                    building: card.site,
                    age: card.age,
                    requires: crate::TechRequirement::None,
                    cost: card.baseline.cost,
                    seconds: card.baseline.seconds,
                    effect: crate::TechEffect::Catalogue,
                }
            }
        };
        if let Some(base) = self.0.and_then(|rules| rules.tech(tech)) {
            row.cost = base.cost;
            row.seconds = base.seconds;
        }
        Some(row)
    }

    pub fn technologies(self) -> impl Iterator<Item = crate::TechRules> {
        (0..Tech::CODE_COUNT)
            .filter_map(|code| Tech::from_code(code as u8))
            .filter_map(move |tech| self.technology(tech))
    }

    pub fn unit(self, kind: UnitKind) -> Option<UnitEntry<'a>> {
        if self.0.is_none() {
            return Catalogue(Some(CivilisationRules::public())).unit(kind);
        }
        if self.0.is_some_and(|rules| !rules.unit_available(kind)) {
            return None;
        }
        let row = self.0.and_then(|rules| rules.imported_unit(kind));
        let defaults: &'static [_] = &crate::UNIT_COMBAT;
        let combat = self
            .0
            .and_then(|rules| rules.unit(kind))
            .or_else(|| defaults.get(kind as usize))?;
        let binding = self.0.and_then(|rules| rules.unit_binding(kind));
        let (name, portrait, class, age, required, sites) = if let Some(data) = binding {
            (
                data.name.as_str(),
                Some(data.native_id),
                Some(data.class),
                data.age,
                data.required,
                data.sites.as_slice(),
            )
        } else if let Some(data) = row {
            (
                data.name.as_str(),
                Some(data.native_id),
                Some(data.unit_class),
                data.age,
                data.required,
                data.training_sites.as_slice(),
            )
        } else {
            let (name, portrait, sites) = aoe_core::unit_roster!(entry kind)?;
            (
                name,
                portrait,
                kind.default_class(),
                kind.required_age(),
                None,
                sites,
            )
        };
        let mut counted = binding
            .and_then(|data| data.counted)
            .or_else(|| row.and_then(|data| data.counted_prerequisites));
        let mut required = required;
        if let (Some(rules), Some(first), None) = (self.0, required, counted) {
            let technologies = rules
                .replacements()
                .filter(|step| step.upgrade.to == kind && step.requirement.required == 1)
                .fold(0, |mask, step| mask | step.requirement.technologies);
            if technologies & first.bit() != 0 && technologies.count_ones() > 1 {
                counted = Some(ResearchPrerequisites {
                    technologies,
                    required: 1,
                });
                required = None;
            }
        }
        let (effects, range_stat) = match row {
            Some(data) => (
                data.stat_effects.as_slice(),
                super::NativeUnitStat::DisplayedRange,
            ),
            None => (
                self.0
                    .and_then(|rules| rules.bonuses.stock_unit_effects.get(&kind))
                    .map_or(&[][..], Vec::as_slice),
                super::NativeUnitStat::Range,
            ),
        };
        Some(UnitEntry {
            effects,
            range_stat,
            dat_class: class,
            buttons: binding.map_or(&[], |data| data.buttons.as_slice()),
            kind,
            name,
            portrait,
            class: kind.class(class),
            combat,
            age,
            required,
            counted,
            sites,
        })
    }

    pub fn units(self) -> impl Iterator<Item = UnitEntry<'a>> {
        UnitKind::CODES
            .iter()
            .copied()
            .filter_map(move |kind| self.unit(kind))
    }

    pub fn queue(self, building: BuildingKind) -> impl Iterator<Item = UnitEntry<'a>> {
        self.units()
            .filter(move |unit| unit.site(building).is_some())
    }
}

impl crate::GameWorld {
    /// Producer indexes are built once when the seat is installed.
    pub fn training_queue(
        &self,
        player: aoe_core::PlayerId,
        building: BuildingKind,
    ) -> &[UnitKind] {
        self.economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .map_or_else(
                || crate::trainable_units(building),
                |seat| seat.queues[building as usize].as_slice(),
            )
    }

    pub(crate) fn military_sites(&self, player: aoe_core::PlayerId) -> &[BuildingKind] {
        use BuildingKind::*;
        self.economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .map_or(
                &[Barracks, ArcheryRange, Stable, SiegeWorkshop, Castle],
                |seat| &seat.military_sites,
            )
    }

    /// Converted soldiers keep the class of their original roster.
    pub fn unit_class(&self, player: aoe_core::PlayerId, kind: UnitKind) -> aoe_core::UnitClass {
        kind.class(self.dat_class(player, kind))
    }

    pub(crate) fn dat_class(&self, player: aoe_core::PlayerId, kind: UnitKind) -> Option<i16> {
        let class = self
            .economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .map_or(-1, |seat| seat.classes[kind as usize]);
        if class >= 0 {
            return Some(class);
        }
        kind.default_class().or_else(|| {
            self.imported_unit_stats(player, kind)
                .map(|row| row.unit_class)
        })
    }
}

impl super::TriggeredUpgrade {
    /// Validate the complete graph, including paths that cross the boundary
    /// between the table and a seat. Two sources can share a successor.
    pub(crate) fn acyclic(steps: impl Iterator<Item = Self>) -> bool {
        let mut edges = vec![Vec::new(); UnitKind::COUNT];
        let mut incoming = [0_usize; UnitKind::COUNT];
        for step in steps {
            let super::UnitUpgrade { from, to } = step.upgrade;
            edges[from as usize].push(to);
            incoming[to as usize] += 1;
        }
        let mut roots: Vec<_> = UnitKind::CODES
            .into_iter()
            .filter(|&kind| incoming[kind as usize] == 0)
            .collect();
        while let Some(from) = roots.pop() {
            for &to in &edges[from as usize] {
                let left = &mut incoming[to as usize];
                *left -= 1;
                if *left == 0 {
                    roots.push(to);
                }
            }
        }
        incoming.iter().all(|&count| count == 0)
    }
}

/// Follow replacements across research lines. A technology can replace an
/// intermediate rank, so always reconsider the resulting kind. Bound walks
/// even for a cyclic or malformed input, without allocation.
pub(crate) fn resolve(
    mut kind: UnitKind,
    researched: u128,
    replacements: impl Iterator<Item = super::TriggeredUpgrade> + Clone,
) -> UnitKind {
    for _ in 0..UnitKind::COUNT {
        if let Some(next) = replacements
            .clone()
            .find(|step| step.upgrade.from == kind && step.requirement.met(researched))
        {
            kind = next.upgrade.to;
            continue;
        }
        break;
    }
    kind
}

pub(crate) fn line_roots(
    steps: impl IntoIterator<Item = super::TriggeredUpgrade>,
    families: impl IntoIterator<Item = (UnitKind, UnitKind)>,
) -> [UnitKind; UnitKind::COUNT] {
    let mut previous = UnitKind::CODES;
    previous[UnitKind::TrebuchetUnpacked as usize] = UnitKind::Trebuchet;
    for step in steps {
        let (from, to) = (step.upgrade.from, step.upgrade.to);
        if from != to && previous[to as usize] == to {
            previous[to as usize] = from;
        }
    }
    let mut roots = previous;
    for root in &mut roots {
        for _ in 0..UnitKind::COUNT {
            let from = previous[*root as usize];
            if from == *root {
                break;
            }
            *root = from;
        }
    }
    // A companion may start an age earlier (Serjeant at the Donjon).
    // If the elite actors share a Castle family, join the entire lines.
    let mut primary = UnitKind::CODES;
    for (actor, castle) in families {
        if actor != castle {
            primary[roots[actor as usize] as usize] = roots[castle as usize];
        }
    }
    roots.map(|kind| primary[kind as usize])
}

impl CivilisationRules {
    pub(in crate::game_world::civilisation) fn availability_valid(&self) -> bool {
        UnitKind::CODES[UnitKind::ALL.len()..]
            .iter()
            .all(|&kind| !self.unit_available(kind) || self.imported_unit(kind).is_some())
            && BuildingKind::CODES[BuildingKind::ALL.len()..]
                .iter()
                .all(|&kind| {
                    !self.building_available(kind) || self.imported_building(kind).is_some()
                })
    }

    /// The Castle actor of each unique unit, including its alternate-site copy.
    pub fn castle_unit_families(&self) -> BTreeMap<UnitKind, UnitKind> {
        castle_families(
            Catalogue(Some(self))
                .units()
                .filter(|row| !row.sites.is_empty())
                .map(|row| {
                    (
                        row.kind,
                        row.name,
                        row.age,
                        row.site(BuildingKind::Castle).is_some(),
                    )
                }),
        )
    }

    pub fn is_castle_unit(&self, kind: UnitKind) -> bool {
        self.castle_unit_families().get(&kind) == Some(&kind)
    }

    pub fn production_lines(&self) -> [UnitKind; UnitKind::COUNT] {
        line_roots(self.replacements(), self.castle_unit_families())
    }
}

/// A second producer may have a companion DAT actor with its own training
/// terms. At the same age the two actors have the same display name. Share
/// their production line without changing the order's actual unit code.
pub(super) fn castle_families<'a>(
    rows: impl Iterator<Item = (UnitKind, &'a str, Age, bool)>,
) -> BTreeMap<UnitKind, UnitKind> {
    let common = crate::trainable_units(BuildingKind::Castle);
    let mut primaries = BTreeMap::new();
    let mut family = BTreeMap::new();
    let mut others = Vec::new();
    for (kind, name, age, castle) in rows {
        if castle && !common.contains(&kind) {
            primaries.insert((name, age), kind);
            family.insert(kind, kind);
        } else if !castle {
            others.push((kind, name, age));
        }
    }
    for (kind, name, age) in others {
        if let Some(&primary) = primaries.get(&(name, age)) {
            family.insert(kind, primary);
        }
    }
    family
}

/// Menus submit the unlocked rank. Trace gated ranks back to the order
/// that supplied them, stopping at an independently trainable actor.
pub(crate) fn order_source(
    mut kind: UnitKind,
    researched: u128,
    steps: impl Iterator<Item = super::TriggeredUpgrade> + Clone,
    gate: impl Fn(UnitKind) -> u128,
) -> UnitKind {
    for _ in 0..UnitKind::COUNT {
        let mask = gate(kind);
        if mask & researched == 0 {
            break;
        }
        let mut parents = steps.clone().filter(|s| {
            s.upgrade.to == kind
                && s.requirement.technologies & mask != 0
                && s.requirement.met(researched)
        });
        let Some(first) = parents.next() else {
            break;
        };
        if parents.any(|next| next.upgrade.from != first.upgrade.from) {
            break;
        }
        kind = first.upgrade.from;
    }
    kind
}

impl CivilisationRules {
    pub(crate) fn training_source(&self, kind: UnitKind, researched: u128) -> UnitKind {
        order_source(kind, researched, self.replacements(), |k| {
            Catalogue(Some(self)).unit(k).map_or(0, |r| {
                r.required.map_or(0, Tech::bit) | r.counted.map_or(0, |n| n.technologies)
            })
        })
    }
}
