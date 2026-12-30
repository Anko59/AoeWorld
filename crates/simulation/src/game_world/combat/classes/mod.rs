//! DE class components, compiled into allocation-free attacker/victim tables.
//! Base melee/pierce components use the researched tables at impact.
//! Sources and the complete roster: docs/gameplay/hidden-bonuses.md.
use crate::{BuildingKind, GameWorld, Tech, UnitKind};
use aoe_core::EntityId;

pub(super) mod profiles;
mod unit_kinds;
use profiles::{Class, building_armour, building_attacks, unit_armour, unit_attacks};

const UNITS: usize = super::UNIT_COMBAT.len();
const KINDS: usize = UNITS + super::BUILDING_COMBAT.len();
static BONUSES: [[[u16; KINDS]; KINDS]; 2] = bonus_tables(false);
static SECONDARY_BONUSES: [[[u16; KINDS]; 2]; 2] = {
    let t = bonus_tables(true);
    let tower = UNITS + BuildingKind::WatchTower as usize;
    let castle = UNITS + BuildingKind::Castle as usize;
    [[t[0][tower], t[0][castle]], [t[1][tower], t[1][castle]]]
};

const fn bonus_tables(secondary: bool) -> [[[u16; KINDS]; KINDS]; 2] {
    let mut tables = [[[0; KINDS]; KINDS]; 2];
    let mut masonry = 0;
    while masonry < 2 {
        let mut a = 0;
        while a < KINDS {
            let attacks = if a < UNITS {
                unit_attacks(super::UNIT_COMBAT[a].kind)
            } else {
                building_attacks(super::BUILDING_COMBAT[a - UNITS].kind, secondary)
            };
            let mut v = 0;
            while v < KINDS {
                let armour = if v < UNITS {
                    unit_armour(super::UNIT_COMBAT[v].kind)
                } else {
                    building_armour(super::BUILDING_COMBAT[v - UNITS].kind)
                };
                let mut i = 0;
                while i < attacks.len() {
                    let mut j = 0;
                    while j < armour.len() {
                        if attacks[i].0 as u8 == armour[j].0 as u8 {
                            let extra = if masonry == 1
                                && v >= UNITS
                                && masonry_kind(super::BUILDING_COMBAT[v - UNITS].kind)
                                && armour[j].0 as u8 == Class::Building as u8
                            {
                                3
                            } else {
                                0
                            };
                            let damage = attacks[i].1 - armour[j].1 - extra;
                            if damage > 0 {
                                tables[masonry][a][v] += damage as u16;
                            }
                        }
                        j += 1;
                    }
                    i += 1;
                }
                v += 1;
            }
            a += 1;
        }
        masonry += 1;
    }
    tables
}

// Entries not present in the compiled base damage table have their
// damage components in the seat profile. Never alias a building column.
fn unit_column(kind: UnitKind) -> Option<usize> {
    ((kind as usize) < UNITS).then_some(kind as usize)
}

fn building_column(kind: BuildingKind) -> Option<usize> {
    (UNITS + (kind as usize) < KINDS).then_some(UNITS + kind as usize)
}

pub(super) fn unit_bonus(attacker: UnitKind, victim: UnitKind) -> u16 {
    unit_column(attacker)
        .zip(unit_column(victim))
        .map_or(0, |(a, b)| BONUSES[0][a][b])
}

pub fn unit_building_bonus(attacker: UnitKind, target: BuildingKind) -> u16 {
    unit_column(attacker)
        .zip(building_column(target))
        .map_or(0, |(a, b)| BONUSES[0][a][b])
}

/// The damage classes of a plain melee or pierce hit.
const BASE_PIERCE: i16 = 3;
const BASE_MELEE: i16 = 4;

impl crate::civilisation::CivilisationRules {
    /// The class bonus between two units by these rules' damage profiles;
    /// the compiled table where the attacker has none. Melee and pierce are
    /// the plain attack, not a bonus.
    pub fn counter_bonus(&self, attacker: UnitKind, target: UnitKind) -> u16 {
        let Some(attack) = self.unit_damage(attacker) else {
            return unit_bonus(attacker, target);
        };
        let worn = self.unit_damage(target);
        let compiled = |id| {
            unit_armour(target)
                .iter()
                .find_map(|&(class, value)| (id == class as i16).then_some(value))
                .unwrap_or(1_000)
        };
        attack
            .attacks
            .iter()
            .filter(|&&(id, _)| !matches!(id, BASE_PIERCE | BASE_MELEE))
            .map(|&(id, amount)| {
                let armour = worn.map_or_else(|| compiled(id), |worn| worn.armour(id));
                (i32::from(amount) - i32::from(armour)).max(0)
            })
            .sum::<i32>()
            .min(i32::from(u16::MAX)) as u16
    }
}

pub(super) const fn masonry_kind(kind: BuildingKind) -> bool {
    !matches!(kind, BuildingKind::Farm) && !kind.is_barrier()
}

impl GameWorld {
    /// The row of the armour tables a unit wears: a Captain wears his type's. A seat
    /// without a civilisation keeps the mounted one.
    pub(super) fn armour_kind(&self, player: aoe_core::PlayerId, kind: UnitKind) -> UnitKind {
        if kind != UnitKind::Captain {
            return kind;
        }
        match self.dat_class(player, kind) {
            Some(6) => UnitKind::Militia,
            Some(0) => UnitKind::Archer,
            Some(36) => UnitKind::CavalryArcher,
            _ => UnitKind::Knight,
        }
    }

    pub(in crate::game_world) fn unit_damage_bonus(&self, kind: UnitKind, target: EntityId) -> u16 {
        let Some(column) = unit_column(kind) else {
            return 0;
        };
        self.unit(target).map_or_else(
            || self.building_class_bonus(column, target),
            |v| super::military::class_bonus(kind, self.armour_kind(v.player, v.kind)),
        )
    }

    pub(super) fn building_damage_bonus(&self, kind: BuildingKind, target: EntityId) -> u16 {
        building_column(kind).map_or(0, |column| self.class_damage_bonus(column, target))
    }

    pub(super) fn secondary_damage_bonus(&self, kind: BuildingKind, target: EntityId) -> u16 {
        let index = match kind {
            BuildingKind::WatchTower | BuildingKind::GuardTower | BuildingKind::Keep => 0,
            BuildingKind::Castle => 1,
            _ => return self.building_damage_bonus(kind, target),
        };
        if let Some(v) = self.unit(target) {
            return unit_column(self.armour_kind(v.player, v.kind))
                .map_or(0, |c| SECONDARY_BONUSES[0][index][c]);
        }
        self.building(target)
            .and_then(|v| {
                let column = building_column(v.kind)?;
                Some(SECONDARY_BONUSES[usize::from(self.building_has_masonry(&v))][index][column])
            })
            .unwrap_or(0)
    }

    fn class_damage_bonus(&self, attacker: usize, target: EntityId) -> u16 {
        if let Some(v) = self.unit(target) {
            return unit_column(self.armour_kind(v.player, v.kind))
                .map_or(0, |c| BONUSES[0][attacker][c]);
        }
        self.building_class_bonus(attacker, target)
    }

    fn building_class_bonus(&self, attacker: usize, target: EntityId) -> u16 {
        self.building(target)
            .and_then(|v| {
                let column = building_column(v.kind)?;
                Some(BONUSES[usize::from(self.building_has_masonry(&v))][attacker][column])
            })
            .unwrap_or(0)
    }

    pub(super) fn building_has_masonry(&self, b: &crate::GameBuilding) -> bool {
        masonry_kind(b.kind) && self.has_researched(b.player, Tech::Masonry)
    }
}
