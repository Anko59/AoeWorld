//! What a civilisation's own technology does, in words, read from the tables the
//! rules read. A change the game does not apply is in none of them, so the text
//! never promises it; a technology with no text does nothing here.
use super::*;
use crate::civilisation::{CivilisationRules, CreationTarget, NativePriceEffect, PriceTarget};
use crate::game_world::civilisation::bonuses::multiply;
use crate::{DamageKind, UnitCombat};
use aoe_core::UnitClass;

/// Names of one kind of subject with everything the technology does to it.
type Changes = Vec<(String, Vec<String>)>;

fn add(changes: &mut Changes, subject: &str, change: String) {
    match changes.iter_mut().find(|row| row.0 == subject) {
        Some(row) if row.1.contains(&change) => {}
        Some(row) => row.1.push(change),
        None => changes.push((subject.to_owned(), vec![change])),
    }
}

impl CivilisationRules {
    /// The effect text of the imported technology `tech`; empty when the game
    /// applies nothing for it.
    pub fn research_effect(&self, tech: Tech) -> String {
        let mut parts = self.replaced(tech);
        let unlocked = self.unlocked(tech);
        if !unlocked.is_empty() {
            parts.push(format!("Unlocks {}", unlocked.join(", ")));
        }
        parts.extend(self.unit_changes(tech));
        parts.extend(self.building_changes(tech));
        let needed: Vec<_> = self
            .imported_research
            .iter()
            .filter(|&(&other, row)| {
                other != tech
                    && self.tech_available(other)
                    && row
                        .baseline
                        .requirement
                        .is_some_and(|need| need.technologies & tech.bit() != 0)
            })
            .map(|(_, row)| row.name.clone())
            .collect();
        if !needed.is_empty() {
            parts.push(format!("Needed for {}", needed.join(", ")));
        }
        parts.join(" · ")
    }

    fn unit_name(&self, kind: UnitKind) -> String {
        Catalogue(Some(self))
            .unit(kind)
            .map_or_else(|| words(kind), |row| row.name.to_owned())
    }

    fn building_name(&self, kind: BuildingKind) -> String {
        Catalogue(Some(self))
            .building(kind)
            .map_or_else(|| words(kind), |row| row.name.to_owned())
    }

    fn replaced(&self, tech: Tech) -> Vec<String> {
        let mut rows = Vec::new();
        for step in self.replacements() {
            if step.requirement.technologies & tech.bit() != 0
                && self.unit_available(step.upgrade.to)
            {
                let from = self.unit_name(step.upgrade.from);
                let row = format!("{from} → {}", self.unit_name(step.upgrade.to));
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
        }
        for step in self.building_upgrades() {
            if step.tech == tech {
                let from = self.building_name(step.from);
                rows.push(format!("{from} → {}", self.building_name(step.to)));
            }
        }
        rows
    }

    fn unlocked(&self, tech: Tech) -> Vec<String> {
        let mut names = Vec::new();
        for unit in Catalogue(Some(self)).units() {
            let needs = unit.required == Some(tech)
                || unit.sites.iter().any(|site| site.required == Some(tech))
                || unit
                    .counted
                    .is_some_and(|need| need.technologies & tech.bit() != 0);
            if needs && !unit.sites.is_empty() && !names.iter().any(|name| name == unit.name) {
                names.push(unit.name.to_owned());
            }
        }
        for building in Catalogue(Some(self)).buildings() {
            if building.required == Some(tech) && self.building_available(building.kind) {
                names.push(building.name.to_owned());
            }
        }
        names
    }

    fn unit_changes(&self, tech: Tech) -> Vec<String> {
        let units: Vec<_> = Catalogue(Some(self)).units().collect();
        let mut changes = Changes::new();
        for unit in &units {
            for effect in netted(unit.effects, tech) {
                let text = stat_change(&effect, Some(unit.combat));
                add(&mut changes, unit.name, text);
            }
            let target = PriceTarget::Unit(unit.kind);
            for effect in self.price_changes(target, tech) {
                add(&mut changes, unit.name, price_change(effect));
            }
            if let Some(text) = self.speed_change(CreationTarget::Unit(unit.kind), tech, "trains") {
                add(&mut changes, unit.name, text);
            }
        }
        // A packed Trebuchet unpacks into a kind no tree lists.
        let unpacked = UnitKind::TrebuchetUnpacked;
        if self.unit_available(UnitKind::Trebuchet) && !self.unit_available(unpacked) {
            let effects = self.bonuses.stock_unit_effects.get(&unpacked);
            for effect in netted(effects.into_iter().flatten(), tech) {
                let name = self.unit_name(UnitKind::Trebuchet);
                add(&mut changes, &name, stat_change(&effect, None));
            }
        }
        let classes: Vec<_> = units.iter().map(|u| (u.name, u.class)).collect();
        summarise(changes, &classes)
    }

    fn building_changes(&self, tech: Tech) -> Vec<String> {
        let mut changes = Changes::new();
        for building in Catalogue(Some(self)).buildings() {
            if !self.building_available(building.kind) {
                continue;
            }
            let kind = building.kind;
            for effect in netted(self.building_durability(kind), tech) {
                add(&mut changes, building.name, stat_change(&effect, None));
            }
            for effect in self.price_changes(PriceTarget::Building(kind), tech) {
                add(&mut changes, building.name, price_change(effect));
            }
            let target = CreationTarget::Site(kind);
            if let Some(text) = self.speed_change(target, tech, "works") {
                add(&mut changes, building.name, text);
            }
        }
        summarise(changes, &[])
    }

    fn price_changes(
        &self,
        target: PriceTarget,
        tech: Tech,
    ) -> impl Iterator<Item = &NativePriceEffect> {
        self.prices
            .by_target
            .get(&target)
            .into_iter()
            .flatten()
            .filter(move |effect| effect.tech == tech)
    }

    fn speed_change(&self, target: CreationTarget, tech: Tech, verb: &str) -> Option<String> {
        let factor = self
            .creation_effects
            .get(&target)?
            .iter()
            .filter(|row| row.0 == Some(tech))
            .map(|row| row.1)
            .reduce(multiply)?;
        // The factor multiplies the time: 8,000 is a quarter faster.
        let rate = (100_000_000_u64 + u64::from(factor) / 2) / u64::from(factor.max(1));
        Some(if rate >= 10_000 {
            format!("{verb} {}% faster", (rate - 10_000 + 50) / 100)
        } else {
            format!("{verb} {}% slower", (10_000 - rate + 50) / 100)
        })
    }
}

/// What `tech` leaves of each stat. The source takes some back with a second
/// change, and a text must not promise what cancels out.
fn netted<'a>(
    effects: impl IntoIterator<Item = &'a NativeUnitEffect>,
    tech: Tech,
) -> Vec<NativeUnitEffect> {
    use NativeStatChange::{Add, Multiply};
    let mut rows: Vec<NativeUnitEffect> = Vec::new();
    for effect in effects.into_iter().filter(|effect| effect.tech == tech) {
        // The combat ability is a set of flags, not an amount.
        let same = rows
            .iter_mut()
            .find(|row| row.stat == effect.stat && effect.stat != NativeUnitStat::CombatAbility);
        match (same, effect.change) {
            (Some(row), change) => match (row.change, change) {
                (Add(a), Add(b)) => row.change = Add(a.saturating_add(b)),
                (Multiply(a), Multiply(b)) => {
                    let product = (i64::from(a) * i64::from(b) + 5_000) / 10_000;
                    row.change = Multiply(i32::try_from(product).unwrap_or(i32::MAX));
                }
                _ => rows.push(*effect),
            },
            (None, _) => rows.push(*effect),
        }
    }
    rows.retain(|row| match row.change {
        Add(amount) => amount != 0,
        // Within half a percent of no change.
        Multiply(factor) => factor.abs_diff(10_000) >= 50,
        _ => true,
    });
    rows
}

/// `+1`, `-0.5`: hundredths with no trailing zeros.
fn signed(hundredths: i32) -> String {
    let sign = if hundredths < 0 { '-' } else { '+' };
    format!("{sign}{}", plain(hundredths))
}

fn plain(hundredths: i32) -> String {
    let value = hundredths.unsigned_abs();
    let text = format!("{}.{:02}", value / 100, value % 100);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn percent(permyriad: i32) -> String {
    format!("{}%", signed(permyriad.saturating_sub(10_000)))
}

/// Armour and attack classes, as the combat tables number them.
fn class_name(class: i16) -> &'static str {
    match class {
        1 => "infantry",
        5 => "war elephants",
        8 => "cavalry",
        11 => "buildings",
        13 => "stone defences",
        15 => "archers",
        16 => "ships",
        17 => "rams",
        20 => "siege weapons",
        21 => "standard buildings",
        22 => "walls and gates",
        23 => "gunpowder units",
        25 => "Monks",
        26 => "castles",
        27 => "spearmen",
        28 => "mounted archers",
        30 => "camels",
        34 => "Fishing Ships",
        38 => "skirmishers",
        _ => "some targets",
    }
}

fn stat_change(effect: &NativeUnitEffect, combat: Option<&UnitCombat>) -> String {
    use NativeStatChange::{Add, Multiply, Set};
    use NativeUnitStat::*;
    let primary = combat.map(|c| match c.attack_kind {
        DamageKind::Melee => 4,
        DamageKind::Pierce => 3,
    });
    let label = match effect.stat {
        HitPoints => "HP".into(),
        LineOfSight => "sight".into(),
        Speed => "movement speed".into(),
        Armour(3) => "pierce armor".into(),
        Armour(4) => "melee armor".into(),
        Armour(class) => format!("armor against {} bonuses", class_name(class)),
        Attack(3) if primary != Some(4) => "attack".into(),
        Attack(4) if primary != Some(3) => "attack".into(),
        Attack(3) => "pierce attack".into(),
        Attack(4) => "melee attack".into(),
        Attack(class) => format!("attack against {}", class_name(class)),
        Reload => "time between attacks".into(),
        Range | DisplayedRange => "range".into(),
        Accuracy => "accuracy".into(),
        BlastRadius => "blast radius".into(),
        BlastDamage => "blast damage".into(),
        BlastAttackLevel => return "wider blast damage".into(),
        Projectiles => "projectiles".into(),
        Regeneration => {
            return match effect.change {
                Add(n) | Set(n) => format!("regenerates {} HP a minute", plain(n)),
                Multiply(f) => format!("{} regeneration", percent(f)),
            };
        }
        CombatAbility => {
            let (Add(n) | Set(n) | Multiply(n)) = effect.change;
            return match (n / 100) & 3 {
                1 => "attacks ignore armor".into(),
                2 => "resists attacks that ignore armor".into(),
                _ => "attacks ignore armor and resists such attacks".into(),
            };
        }
        // The trait is in percent.
        DamageReflection => {
            let (Add(n) | Set(n) | Multiply(n)) = effect.change;
            return format!("returns {n}% of melee damage");
        }
        BonusResistance => {
            let (Add(n) | Set(n) | Multiply(n)) = effect.change;
            return format!("takes {n}% less bonus damage");
        }
    };
    match effect.change {
        Add(n) => format!("{} {label}", signed(n)),
        Multiply(f) => format!("{} {label}", percent(f)),
        Set(n) => format!("{label} becomes {}", plain(n)),
    }
}

fn price_change(effect: &NativePriceEffect) -> String {
    use NativeStatChange::{Add, Multiply, Set};
    let what = effect.resource.map_or_else(
        || "price".to_owned(),
        |resource| format!("{} price", words(resource).to_lowercase()),
    );
    match effect.change {
        Add(n) => format!("{} {what}", signed(n)),
        Multiply(f) => format!("{} {what}", percent(f)),
        Set(n) => format!("{what} becomes {}", plain(n)),
    }
}

/// One line per set of changes, naming a whole class where all of it changes.
fn summarise(changes: Changes, classes: &[(&str, UnitClass)]) -> Vec<String> {
    let mut groups: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    for (subject, list) in changes {
        match groups.iter_mut().find(|group| group.1 == list) {
            Some(group) => group.0.push(subject),
            None => groups.push((vec![subject], list)),
        }
    }
    groups
        .into_iter()
        .map(|(mut names, list)| {
            for class in ALL_CLASSES {
                let mut members: Vec<_> = classes
                    .iter()
                    .filter(|row| row.1 == class.0)
                    .map(|row| row.0)
                    .collect();
                members.sort_unstable();
                members.dedup();
                if members.len() > 2 && members.iter().all(|m| names.iter().any(|n| n == m)) {
                    names.retain(|name| !members.contains(&name.as_str()));
                    names.push(class.1.to_owned());
                }
            }
            format!("{}: {}", names.join(", "), list.join(", "))
        })
        .collect()
}

const ALL_CLASSES: [(UnitClass, &str); 8] = [
    (UnitClass::Infantry, "All infantry"),
    (UnitClass::Ranged, "All ranged soldiers"),
    (UnitClass::Cavalry, "All cavalry"),
    (UnitClass::Siege, "All siege weapons"),
    (UnitClass::Villager, "All villagers"),
    (UnitClass::Monk, "All Monks"),
    (UnitClass::Ship, "All ships"),
    (UnitClass::Trade, "All trade units"),
];

/// `FishingShip` as "Fishing Ship".
fn words(value: impl std::fmt::Debug) -> String {
    let mut words = String::new();
    for ch in format!("{value:?}").chars() {
        if ch.is_ascii_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.push(ch);
    }
    words
}
