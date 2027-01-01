//! Compile ordered catalogue commands into immutable seat rules.
use crate::civilisation::CivilisationRules;
pub mod bindings;
mod compile;
pub mod imported;
mod pack;
mod passive;
pub use pack::*;

impl Civilisation {
    /// The rules of a civilisation that already holds its match-start bonuses.
    pub fn compiled(&self, slots: &imported::Slots) -> Result<CivilisationRules, String> {
        let mut rules = CivilisationRules::empty(self.id);
        rules.set_name(self.name.clone());
        self.apply_passive_economy(&mut rules);
        self.compile_catalogue(slots, &mut rules)?;
        Ok(rules)
    }
}

use crate::TechRules;
use std::sync::LazyLock;

fn bundled_rules() -> Result<CivilisationRules, String> {
    let pack: CivilisationPack =
        serde_json::from_str(include_str!("default.json")).map_err(|error| error.to_string())?;
    let mut civ = pack
        .civilisations
        .into_iter()
        .next()
        .ok_or("missing public seat")?;
    civ.apply_passive_objects()?;
    civ.compiled(&imported::Slots::default())
}

impl CivilisationRules {
    pub fn public() -> &'static Self {
        static RULES: LazyLock<CivilisationRules> = LazyLock::new(|| {
            bundled_rules()
                .unwrap_or_else(|error| unreachable!("invalid bundled catalogue: {error}"))
        });
        &RULES
    }
}

pub(crate) fn standard_cards() -> Vec<TechRules> {
    let rules = CivilisationRules::public();
    crate::Tech::ALL
        .iter()
        .filter_map(|&tech| rules.card(tech))
        .collect()
}
