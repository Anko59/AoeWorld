//! Public command rows. An unbound site has no housing, services,
//! construction or price. A seat must supply the actual building.
use super::{Age, BUILDING_RULES, BuildingKind, BuildingRules, NO_UNITS, NONE, cost};

impl BuildingRules {
    pub(crate) const fn unbound(kind: BuildingKind) -> Self {
        Self {
            kind,
            cost: cost(0, 0, 0, 0),
            build_seconds: 0,
            max_hp: 1,
            side: 1,
            depth: 1,
            los: 0,
            population_support: 0,
            accepts: NONE,
            trainable: NO_UNITS,
            requires: None,
            buildable: false,
            blocks: true,
            food: 0,
            age: Age::Dark,
        }
    }
}

pub(super) static ROWS: [BuildingRules; BuildingKind::CODES.len()] = {
    let mut rows = [BuildingRules::unbound(BuildingKind::TownCenter); BuildingKind::CODES.len()];
    let mut code = 0;
    while code < rows.len() {
        rows[code] = if code < BUILDING_RULES.len() {
            BUILDING_RULES[code]
        } else {
            BuildingRules::unbound(BuildingKind::CODES[code])
        };
        code += 1;
    }
    rows
};
