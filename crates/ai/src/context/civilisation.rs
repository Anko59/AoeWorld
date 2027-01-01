use aoe_sdk::rules::{Civilisation, Technology, UnitProfile};
use aoe_sdk::{Age, BuildingKind, Stockpile, Tech, UnitKind};

use super::{Context, Cost};
use crate::roster::{self, profile};
use crate::view::{Unit, View};

fn cost(stock: Stockpile) -> Cost {
    [stock.food, stock.wood, stock.gold, stock.stone]
}

fn unit_profile(civ: Option<&Civilisation>, kind: UnitKind) -> UnitProfile {
    civ.and_then(|rules| rules.unit_profile(kind))
        .unwrap_or_else(|| profile(kind))
}

fn fighter(civ: Option<&Civilisation>, kind: UnitKind) -> Option<UnitProfile> {
    if matches!(
        kind,
        UnitKind::Villager | UnitKind::General | UnitKind::Captain | UnitKind::Spy
    ) || (kind == UnitKind::Scout && civ.is_none())
    {
        return None;
    }
    let row = unit_profile(civ, kind);
    row.armed.then_some(row)
}

pub(super) fn forces<'a>(
    world: &dyn View,
    units: &'a [Unit],
) -> (Vec<Unit>, Vec<&'a Unit>, Vec<Unit>) {
    let civ = world.civilisation();
    let starting_scout = civ.and_then(|rules| {
        world.primary_unit_id().or_else(|| {
            units
                .iter()
                .find(|u| u.kind == rules.starting_scout())
                .map(|u| u.id)
        })
    });
    let mut scouts = Vec::new();
    let mut army = Vec::new();
    let mut fleet = Vec::new();
    // Whether each kind met so far fights at sea, on land or not at all: the
    // rules are asked once for a kind, not once for a unit.
    let mut kinds: Vec<(UnitKind, Option<bool>)> = Vec::new();
    for unit in units {
        if starting_scout.map_or(unit.kind == UnitKind::Scout, |id| id == unit.id) {
            scouts.push(unit.clone());
            continue;
        }
        let naval = match kinds.iter().find(|(kind, _)| *kind == unit.kind) {
            Some(&(_, naval)) => naval,
            None => {
                let naval = fighter(civ, unit.kind).map(|row| row.naval);
                kinds.push((unit.kind, naval));
                naval
            }
        };
        match naval {
            Some(true) => fleet.push(unit.clone()),
            Some(false) => army.push(unit),
            None => {}
        }
    }
    (scouts, army, fleet)
}

impl<'a> Context<'a> {
    pub fn civilisation(&self) -> Option<&Civilisation> {
        self.civ
    }

    pub fn unit_profile(&self, kind: UnitKind) -> UnitProfile {
        unit_profile(self.civilisation(), kind)
    }

    pub fn land_soldier(&self, kind: UnitKind) -> bool {
        fighter(self.civilisation(), kind).is_some_and(|row| !row.naval)
    }

    pub fn warship(&self, kind: UnitKind) -> bool {
        let row = self.unit_profile(kind);
        row.naval && row.armed
    }

    pub fn land_producer(&self, building: BuildingKind) -> bool {
        self.civilisation().map_or_else(
            || roster::land_producers().contains(&building),
            |civ| civ.has_training(building, |kind| self.land_soldier(kind)),
        )
    }

    fn researched(&self) -> &[Tech] {
        self.economy
            .as_ref()
            .map_or(&[], |eco| eco.researched.as_slice())
    }

    pub fn training_options(&self, building: BuildingKind, age: Age) -> Vec<UnitKind> {
        self.civilisation().map_or_else(
            || roster::options(building, age, self.researched()),
            |civ| civ.training_options(building, age, self.researched()),
        )
    }

    pub fn unit_price(&self, kind: UnitKind) -> Cost {
        self.civilisation().map_or_else(
            || roster::price(kind),
            |civ| cost(civ.unit_cost(kind, self.researched())),
        )
    }

    pub fn building_price(&self, kind: BuildingKind) -> Cost {
        self.civilisation().map_or_else(
            || roster::building_price(kind),
            |civ| cost(civ.building_cost(kind, self.researched())),
        )
    }

    pub fn building_available(&self, kind: BuildingKind) -> bool {
        self.civilisation()
            .is_none_or(|civ| civ.building_available(kind))
    }

    pub fn research_price(&self, tech: Tech) -> Cost {
        if tech == Tech::Spies
            && self.civilisation().is_none_or(|civ| civ.spies_service())
            && let Some(eco) = &self.economy
        {
            return [0, 0, eco.spies.gold, 0];
        }
        let base = self.civilisation().map_or_else(
            || roster::research_price(tech),
            |civ| cost(civ.tech_cost(tech, self.researched())),
        );
        let percent = self
            .economy
            .as_ref()
            .and_then(|eco| eco.research_discounts.iter().find(|d| d.tech == tech))
            .map_or(0, |discount| discount.percent);
        let base = Stockpile {
            food: base[0],
            wood: base[1],
            gold: base[2],
            stone: base[3],
        };
        cost(aoe_sdk::diffused_price(base, percent))
    }

    pub fn technologies(&self) -> &'a [Technology] {
        match self.civ {
            Some(civ) => civ.technologies(),
            None => roster::technology_rows(),
        }
    }

    pub fn meets_technology_prerequisite(&self, row: &Technology) -> bool {
        if self
            .economy
            .as_ref()
            .is_some_and(|eco| eco.blocked_research & row.tech.bit() != 0)
        {
            return false;
        }
        if row.tech == Tech::Spies
            && self.civilisation().is_none_or(|civ| civ.spies_service())
            && self
                .economy
                .as_ref()
                .is_none_or(|eco| eco.spies.targets.is_empty() || !eco.spies.kings.is_empty())
        {
            return false;
        }
        self.civilisation().map_or_else(
            || {
                row.prerequisite
                    .is_none_or(|tech| self.researched().contains(&tech))
            },
            |civ| civ.meets_technology_prerequisite(row, self.researched()),
        )
    }

    /// The strongest passive advantage among ordinary units a site can train.
    pub fn specialist_producer(&self, age: Age) -> Option<BuildingKind> {
        let civ = self.civilisation()?;
        *self.specialists[roster::age_rank(age)].get_or_init(|| {
            let mut best = self.config.civilisation_min_advantage;
            let mut producer = None;
            for kind in [
                BuildingKind::ArcheryRange,
                BuildingKind::Stable,
                BuildingKind::Barracks,
            ] {
                for unit in civ.training_options(kind, age, self.researched()) {
                    let advantage = civ.unit_advantage(unit, age);
                    if self.land_soldier(unit) && advantage > best {
                        best = advantage;
                        producer = Some(kind);
                    }
                }
            }
            producer
        })
    }
}
