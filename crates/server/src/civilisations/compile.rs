//! Project native rows onto the simulation's currently playable kinds.
use super::{Civilisation, NativeCombat, NativeObject, NativeResearch, TreeKind, bindings};
use aoe_simulation::{
    BuildingAttack, BuildingKind, DamageKind, Stockpile, Tech, UnitCost, UnitKind, UnitTraining,
    civilisation::{
        BuildingBaseline, CivilisationRules, NativeDamage, ResearchBaseline, ResearchPrerequisites,
    },
};

impl Civilisation {
    pub(super) fn compile_rules(&self) -> CivilisationRules {
        let mut rules = CivilisationRules::new(self.id);
        for &(kind, id) in bindings::UNITS {
            let available = self.shows(TreeKind::Unit, id);
            rules.set_unit_available(kind, available);
            let stats_id = bindings::unit_stats_id(kind, id);
            if let Some(row) = self.objects.get(&stats_id) {
                // The native row already includes passive garrison effects (attribute 2).
                if kind == UnitKind::TransportShip && row.garrison > 0 {
                    rules.transport_capacity = Some(row.garrison);
                }
                apply_unit(&mut rules, kind, row);
            }
        }
        for &(kind, id) in bindings::BUILDINGS {
            // These existing buildings supply basic services while their native
            // replacement or the Huns' housing bonus has no gameplay binding.
            let essential = matches!(
                kind,
                BuildingKind::House
                    | BuildingKind::LumberCamp
                    | BuildingKind::MiningCamp
                    | BuildingKind::Mill
                    | BuildingKind::Monastery
            );
            let available = self.shows(TreeKind::Building, id);
            rules.set_building_available(kind, essential || available);
            if available && let Some(row) = self.objects.get(&id) {
                let construction = if kind == BuildingKind::TownCenter {
                    self.objects.get(&bindings::TOWN_CENTER_CONSTRUCTION)
                } else {
                    Some(row)
                };
                apply_building(&mut rules, kind, row, construction);
            }
        }
        for &(tech, id) in bindings::TECHS {
            let available = self.tree.iter().any(|n| {
                n.available
                    && ((n.kind == TreeKind::Tech && n.id == id) || n.trigger_tech == Some(id))
            });
            rules.set_tech_available(tech, available);
            if available && let Some(row) = self.research.get(&id) {
                apply_research(&mut rules, tech, row);
            }
        }
        rules
    }

    fn shows(&self, kind: TreeKind, id: u16) -> bool {
        self.tree
            .iter()
            .any(|n| n.id == id && n.kind == kind && n.available)
    }
}

fn apply_unit(rules: &mut CivilisationRules, kind: UnitKind, row: &NativeObject) {
    let mut stat = *aoe_simulation::unit_combat(kind);
    if let Ok(hp) = u16::try_from(row.hp)
        && hp > 0
    {
        stat.hp = hp;
    }
    stat.los = tiles(row.los_hundredths);
    stat.speed_hundredths = row.speed_hundredths.and_then(|v| u32::try_from(v).ok());
    if let Some(combat) = &row.combat {
        rules.set_unit_damage(kind, damage(combat));
        let preferred = match stat.attack_kind {
            DamageKind::Melee => 4,
            DamageKind::Pierce => 3,
        };
        if stat.attack > 0 {
            stat.attack = nonnegative(class_amount(&combat.attacks, preferred));
            stat.range = tiles(combat.range_hundredths).max(1);
            stat.min_range = tiles(combat.min_range_hundredths);
            stat.attack_period_centiseconds = u32::try_from(combat.reload_centiseconds)
                .unwrap_or(0)
                .max(1);
        }
        stat.melee_armour = class_amount(&combat.armours, 4);
        stat.pierce_armour = nonnegative(class_amount(&combat.armours, 3));
    }
    if stat.training.is_some()
        && let Some(location) = row
            .locations
            .iter()
            .find(|l| l.building > 0 && l.seconds > 0)
    {
        stat.training = Some(UnitTraining {
            cost: unit_price(row.cost),
            seconds: location.seconds as u32,
        });
    }
    rules.set_unit(stat);
}

fn apply_building(
    rules: &mut CivilisationRules,
    kind: BuildingKind,
    row: &NativeObject,
    construction: Option<&NativeObject>,
) {
    let builtin = kind.rules();
    let armour = aoe_simulation::building_combat(kind);
    let native = row.combat.as_ref();
    if let Some(combat) = native {
        rules.set_building_damage(kind, damage(combat));
    }
    let attack = if armour.attack.is_some() || kind == BuildingKind::TownCenter {
        native.and_then(building_attack)
    } else {
        None
    };
    let default_footprint = [builtin.side as u8, builtin.depth as u8];
    let footprint = std::array::from_fn(|axis| {
        let value = tiles(row.footprint_hundredths[axis]);
        if (1..=8).contains(&value) {
            value
        } else {
            default_footprint[axis]
        }
    });
    rules.set_building(
        kind,
        BuildingBaseline {
            cost: construction.map_or(builtin.cost, |source| source.cost),
            seconds: construction
                .and_then(|source| source.locations.iter().find(|l| l.seconds > 0))
                .map_or(builtin.build_seconds, |l| l.seconds as u32),
            hp: u16::try_from(row.hp)
                .ok()
                .filter(|&hp| hp > 0)
                .unwrap_or(builtin.max_hp),
            los: tiles(row.los_hundredths),
            footprint,
            melee_armour: native.map_or(armour.melee_armour, |c| class_amount(&c.armours, 4)),
            pierce_armour: native.map_or(armour.pierce_armour, |c| {
                nonnegative(class_amount(&c.armours, 3))
            }),
            attack,
        },
    );
}

pub(super) fn damage(combat: &NativeCombat) -> NativeDamage {
    NativeDamage {
        base_armour: combat.base_armour,
        attacks: combat.attacks.clone(),
        armours: combat.armours.clone(),
        blast: combat.blast,
        accuracy: Some(combat.accuracy),
    }
}

pub(super) fn building_attack(combat: &NativeCombat) -> Option<BuildingAttack> {
    let attack = nonnegative(class_amount(&combat.attacks, 3));
    (attack > 0).then_some(BuildingAttack {
        attack,
        kind: DamageKind::Pierce,
        min_range: tiles(combat.min_range_hundredths),
        range: tiles(combat.range_hundredths),
        period_centiseconds: combat.reload_centiseconds.max(1) as u32,
    })
}

fn apply_research(rules: &mut CivilisationRules, tech: Tech, row: &NativeResearch) {
    let built_in = tech.rules();
    let site = bindings::BUILDINGS
        .iter()
        .find_map(|&(kind, id)| (kind == built_in.building).then_some(id));
    let location = row
        .locations
        .iter()
        .find(|l| Some(l.building as u16) == site)
        .or_else(|| row.locations.iter().find(|l| l.building > 0));
    let seconds = location.and_then(|loc| u32::try_from(loc.seconds).ok());
    let requirement = projected_prerequisites(row);
    rules.set_tech(
        tech,
        ResearchBaseline {
            cost: row.cost,
            seconds: seconds.unwrap_or(built_in.seconds),
            requirement,
        },
    );
}

pub(super) fn projected_prerequisites(row: &NativeResearch) -> Option<ResearchPrerequisites> {
    let mut technologies = 0;
    for &id in &row.prerequisites {
        if let Some(&(tech, _)) = bindings::TECHS
            .iter()
            .find(|(_, candidate)| *candidate == id)
        {
            technologies |= tech.bit();
        }
    }
    // Hidden alternatives have no completion state in the current gameplay.
    // Keep the counted gate among mapped techs. Age and building gates are
    // checked separately by the simulation.
    let required = u32::from(row.required_count).min(technologies.count_ones());
    (required > 0).then_some(ResearchPrerequisites {
        technologies,
        required: required as u8,
    })
}

fn class_amount(classes: &[(i16, i16)], kind: i16) -> i16 {
    classes
        .iter()
        .find_map(|&(id, value)| (kind == id).then_some(value))
        .unwrap_or(0)
}

fn nonnegative(value: i16) -> u16 {
    u16::try_from(value).unwrap_or(0)
}

pub(super) fn tiles(hundredths: i32) -> u8 {
    ((hundredths.saturating_add(50)) / 100).clamp(0, 64) as u8
}

pub(super) fn unit_price(cost: Stockpile) -> UnitCost {
    let Stockpile {
        food,
        wood,
        gold,
        stone,
    } = cost;
    UnitCost {
        food,
        wood,
        gold,
        stone,
    }
}
