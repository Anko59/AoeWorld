//! The public production catalogue. Command codes address rows directly. A
//! match without a pack uses the project defaults through the same view.
use crate::civilisation::{CivilisationRules, ResearchPrerequisites, TrainingSite};
use crate::{Age, BuildingKind, Tech, UnitCombat, UnitKind};

#[derive(Clone, Copy, Debug)]
pub struct Catalogue<'a>(pub Option<&'a CivilisationRules>);

#[derive(Clone, Copy, Debug)]
pub struct UnitEntry<'a> {
    pub kind: UnitKind,
    pub name: &'a str,
    pub portrait: Option<u16>,
    pub class: aoe_core::UnitClass,
    pub combat: &'a UnitCombat,
    pub age: Age,
    pub required: Option<Tech>,
    pub counted: Option<ResearchPrerequisites>,
    pub sites: &'a [TrainingSite],
}

impl UnitEntry<'_> {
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
    pub fn unit(self, kind: UnitKind) -> Option<UnitEntry<'a>> {
        if self.0.is_some_and(|rules| !rules.unit_available(kind)) {
            return None;
        }
        let row = self.0.and_then(|rules| rules.imported_unit(kind));
        let defaults: &'static [_] = &crate::UNIT_COMBAT;
        let combat = self
            .0
            .and_then(|rules| rules.unit(kind))
            .or_else(|| defaults.get(kind as usize))?;
        let (name, portrait, class, age, required, counted, sites) = match row {
            Some(row) => (
                row.name.as_str(),
                Some(row.native_id),
                Some(row.unit_class),
                row.age,
                row.required,
                row.counted_prerequisites,
                row.training_sites.as_slice(),
            ),
            None => {
                let (name, portrait, sites) = aoe_core::unit_roster!(entry kind)?;
                (
                    name,
                    portrait,
                    kind.default_class(),
                    kind.required_age(),
                    kind.required_tech(),
                    None,
                    sites,
                )
            }
        };
        Some(UnitEntry {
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
        let queue = crate::trainable_units(building);
        queue
            .iter()
            .copied()
            .chain(
                self.0
                    .into_iter()
                    .flat_map(|rules| rules.imported_units())
                    .map(|row| row.combat.kind),
            )
            .filter_map(move |kind| self.unit(kind))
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
        if kind.is_imported() {
            self.imported_unit_stats(player, kind)
                .map(|unit| unit.unit_class)
        } else {
            kind.default_class()
        }
    }
}

/// Follow replacements across research lines. A technology can replace an
/// intermediate rank, so always reconsider the resulting kind. Bound walks
/// even for a cyclic or malformed input, without allocation.
pub(crate) fn resolve(
    mut kind: UnitKind,
    mut researched: u128,
    replacements: impl Iterator<Item = super::TriggeredUpgrade> + Clone,
    available: impl Fn(UnitKind) -> bool,
) -> UnitKind {
    for _ in 0..UnitKind::COUNT {
        if let Some(next) = replacements
            .clone()
            .find(|step| step.upgrade.from == kind && step.requirement.met(researched))
        {
            kind = next.upgrade.to;
            continue;
        }
        let next = kind.upgraded(researched);
        if next == kind {
            break;
        }
        if available(next) {
            kind = next;
        } else if let Some(tech) = next
            .required_tech()
            .filter(|tech| researched & tech.bit() != 0)
        {
            researched &= !tech.bit();
        } else {
            break;
        }
    }
    kind
}
