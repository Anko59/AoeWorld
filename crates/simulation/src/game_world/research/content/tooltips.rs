//! Describe the compiled commands and the abilities checked at the point of use.
use crate::game_world::combat::conversion_chance;
use crate::{Tech, TechEffect, TechRules};

#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub fn browser_research_tooltips() -> Vec<String> {
    crate::TECH_RULES
        .iter()
        .map(|rule| tooltip(rule, crate::civilisation::CivilisationRules::public()))
        .collect()
}

pub(crate) fn tooltip(rule: &TechRules, rules: &crate::civilisation::CivilisationRules) -> String {
    use TechEffect::*;
    let tech = rule.tech;
    let mask = tech.bit();
    let mut parts = Vec::new();
    let effect = rules.object_effect(tech);
    if !effect.is_empty() {
        parts.push(effect);
    }
    if let Some(age) = tech.advances_to() {
        let farms = match age {
            crate::Age::Castle => ". Farms grow food 15% slower",
            crate::Age::Imperial => ". Farms grow food 30% slower than before the Castle Age",
            _ => "",
        };
        parts.push(format!(
                "Advance to the {age:?} Age, unlock its buildings, units and research, and upgrade building durability and sight{farms}"
            ));
    }
    if let VillagerEconomy {
        rates,
        construction,
        fishing,
        fish_carry,
        commission,
        tribute,
        food,
        carry,
        capacity_permyriad,
        speed_percent,
    } = rule.effect
    {
        use aoe_core::ResourceKind::*;
        for (name, factor) in [
            ("Construction", construction),
            ("Fishing ship gathering", fishing),
        ] {
            if factor != 10_000 {
                parts.push(format!(
                    "{name}: {:+}% rate",
                    (f64::from(factor) - 10_000.) / 100.
                ));
            }
        }
        if fish_carry != 0 {
            parts.push(format!("Fishing ships: +{fish_carry} carry capacity"));
        }
        for (name, fee) in [("Market commission", commission), ("Tribute fee", tribute)] {
            if let Some(rate) = fee {
                parts.push(format!("{name}: {}%", f64::from(rate) / 100.));
            }
        }
        for resource in [Food, Wood, Gold, Stone] {
            let rate = rates[resource as usize];
            if rate != 10_000 {
                parts.push(format!(
                    "{resource:?} gathering: {:+}% rate",
                    (f64::from(rate) - 10_000.) / 100.
                ));
            }
        }
        for (name, rate) in ["Farming", "Hunting", "Herding", "Shore fishing"]
            .into_iter()
            .zip(&rates[4..])
        {
            if *rate != 10_000 {
                parts.push(format!(
                    "{name}: {:+}% rate",
                    (f64::from(*rate) - 10_000.) / 100.
                ));
            }
        }
        if food != 0 {
            parts.push(format!("New farms: +{food} food"));
        }
        if carry != 0 {
            parts.push(format!("Farmers: +{carry} carry capacity"));
        }
        if capacity_permyriad != 10_000 {
            parts.push(format!(
                "Villagers: {:+}% carry capacity",
                (f64::from(capacity_permyriad) - 10_000.) / 100.
            ));
        }
        if speed_percent != 100 {
            parts.push(format!(
                "Villagers: {:+}% movement speed",
                i32::from(speed_percent) - 100
            ));
        }
    }
    if let Some(strength) = rules.ability(tech, mask) {
        let extra = match tech {
            Tech::Ballistics => "Non-siege projectiles lead moving targets".into(),
            Tech::Devotion | Tech::Faith => format!(
                "Enemy conversion attempts succeed {}% of the time",
                conversion_chance(mask) / 10
            ),
            Tech::HerbalMedicine => format!(
                "Garrison healing: {}% of normal",
                f64::from(strength) / 100.
            ),
            Tech::Theocracy => "Only the successful Monk recovers after a group conversion".into(),
            Tech::Illumination => {
                format!("Monk recovery: {}% of normal", f64::from(strength) / 100.)
            }
            Tech::Atonement => "Monks can convert enemy Monks".into(),
            Tech::Redemption if strength == 1 => "Monks can convert most buildings".into(),
            Tech::Redemption if strength == 2 => "Monks can convert siege units".into(),
            Tech::Redemption => "Monks can convert siege units and most buildings".into(),
            Tech::Heresy => "Your units die when converted".into(),
            Tech::Spies => "Follow enemy Kings for three minutes after recent combat".into(),
            Tech::Incendiaries => "Fire ships damage nearby units when sunk".into(),
            _ => String::new(),
        };
        if !extra.is_empty() {
            parts.push(extra);
        }
    }
    let text = parts.join(" · ");
    if text.chars().count() > 400 {
        let first = text.split(" · ").next().unwrap_or_default();
        let sample = &first[..first.floor_char_boundary(360)];
        format!("{sample}… ({} groups affected)", parts.len())
    } else {
        text
    }
}

impl crate::civilisation::CivilisationRules {
    pub fn research_effect(&self, tech: Tech) -> String {
        self.card(tech)
            .map_or_else(|| self.object_effect(tech), |card| tooltip(&card, self))
    }
}
