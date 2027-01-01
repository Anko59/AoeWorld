//! Runtime mechanics shared by all catalogues.
use super::{Tech, TechMask};
use crate::{Age, BuildingKind, UnitKind};

impl UnitKind {
    /// The militia and spear lines; Fire Lancers and Varangian Guards join them
    /// when those units exist.
    pub const fn is_infantry(self) -> bool {
        matches!(
            self,
            Self::Militia
                | Self::ManAtArms
                | Self::Spearman
                | Self::LongSwordsman
                | Self::Pikeman
                | Self::TwoHandedSwordsman
                | Self::Champion
                | Self::Halberdier
        )
    }
    /// The militia line alone: Gambesons.
    pub const fn is_militia_line(self) -> bool {
        matches!(
            self,
            Self::Militia
                | Self::ManAtArms
                | Self::LongSwordsman
                | Self::TwoHandedSwordsman
                | Self::Champion
        )
    }
    /// Archers and skirmishers: Thumb Ring.
    pub const fn is_archery(self) -> bool {
        matches!(
            self,
            Self::Archer
                | Self::Skirmisher
                | Self::Crossbowman
                | Self::EliteSkirmisher
                | Self::Arbalester
        )
    }
    /// Mounted archers (Parthian Tactics). Content track A appends them here.
    pub const fn is_mounted_archer(self) -> bool {
        matches!(self, Self::CavalryArcher | Self::HeavyCavalryArcher)
    }
}

pub fn building_max_hp(kind: BuildingKind, age: Age, researched: TechMask) -> u16 {
    let base = kind.rules().max_hp;
    let researched = researched
        | [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .into_iter()
            .take(age as usize)
            .fold(0, |mask, tech| mask | tech.bit());
    let effects = crate::civilisation::CivilisationRules::public().building_durability(kind);
    let hp = crate::civilisation::native_stat_value(
        effects,
        crate::civilisation::NativeUnitStat::HitPoints,
        researched,
        i64::from(base) * 100,
    );
    ((hp + 50) / 100).clamp(1, i64::from(u16::MAX)) as u16
}

/// A fee assignment supersedes mandatory predecessors, including cards
/// whose compact codes follow their dependents.
pub(super) fn final_fee(
    rows: impl Iterator<Item = (u8, u16)>,
    requirement: impl Fn(u8) -> Option<crate::civilisation::ResearchPrerequisites>,
) -> Option<u16> {
    let mut replaced = 0_u128;
    let mut result = None;
    for (code, rate) in rows {
        if replaced & (1_u128 << code) != 0 {
            continue;
        }
        result = Some(rate);
        let mut pending = 1_u128 << code;
        while pending != 0 {
            let at = pending.trailing_zeros() as u8;
            pending &= pending - 1;
            if let Some(need) = requirement(at)
                && need.technologies.count_ones() == u32::from(need.required)
            {
                pending |= need.technologies & !replaced;
                replaced |= need.technologies;
            }
        }
    }
    result
}

impl crate::civilisation::CivilisationRules {
    pub fn construction_rate(&self, mask: TechMask) -> u64 {
        self.outcomes(mask)
            .fold(10_000_u64, |total, effect| match effect {
                crate::TechEffect::VillagerEconomy { construction, .. } => {
                    (total.saturating_mul(u64::from(construction)) / 10_000).max(1)
                }
                _ => total,
            })
    }

    pub fn market_rules(&self, mask: TechMask) -> crate::MarketRules {
        let mut rules = crate::MARKET_RULES;
        if let Some(rate) = self.fee(mask, false) {
            rules.commission_permyriad = rate;
        }
        rules
    }

    fn fee(&self, mask: TechMask, tax: bool) -> Option<u16> {
        let rows = self.economy_cards(mask).filter_map(|(code, effect)| {
            let crate::TechEffect::VillagerEconomy {
                commission,
                tribute,
                ..
            } = effect
            else {
                return None;
            };
            Some((code, if tax { tribute? } else { commission? }))
        });
        final_fee(rows, |code| self.tech(Tech::from_code(code)?)?.requirement)
    }

    pub fn tribute_rate(&self, mask: TechMask) -> u16 {
        self.fee(mask, true).unwrap_or(super::BASE_TRIBUTE)
    }

    pub fn tribute_cost(&self, mask: TechMask, amount: u32) -> u64 {
        let amount = u64::from(amount);
        amount + (amount * u64::from(self.tribute_rate(mask))).div_ceil(10_000)
    }
}

impl crate::GameWorld {
    pub fn tribute_rate(&self, player: aoe_core::PlayerId) -> u16 {
        self.research_rules(player)
            .tribute_rate(self.player_economy(player).map_or(0, |row| row.researched))
    }

    pub fn player_market(&self, player: aoe_core::PlayerId) -> crate::MarketRules {
        self.research_rules(player)
            .market_rules(self.player_economy(player).map_or(0, |row| row.researched))
    }
}

impl crate::GameWorld {
    pub(super) fn upgrade_buildings(
        &mut self,
        player: aoe_core::PlayerId,
        from: BuildingKind,
        to: BuildingKind,
    ) {
        let Some(ids) = self.economy.dropoffs.remove(&(player, from)) else {
            return;
        };
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let armed = self.building_attack(player, to).is_some();
        let (base, los) = self.building_base_stats(player, to);
        let hp = self.building_hp_with_research(player, to, base, researched);
        for &id in &ids {
            let upkeep = self.end_upkeep(id);
            if let Some(building) = self.economy.buildings.get_mut(&id) {
                building.kind = to;
                refresh_hit_points(building, hp);
                building.los = los;
                if armed && building.is_complete() {
                    self.combat.tower_ready.entry(id).or_insert(0);
                } else {
                    self.combat.tower_ready.remove(&id);
                }
                self.vision.dirty_buildings.insert(id);
                let footprint = building.footprint;
                self.land_building_changed(id);
                self.steward_building_removed(id, player, footprint);
                self.steward_site_added(id, player, to, footprint);
                self.update_building_vision(id);
            }
            if let Some(from) = upkeep {
                self.upkeep_starts_at(id, from);
            }
        }
        let bucket = self.economy.dropoffs.entry((player, to)).or_default();
        bucket.extend(ids);
        bucket.sort_unstable();
        self.trip_dropoffs_changed(player, from);
        self.trip_dropoffs_changed(player, to);
    }

    pub(super) fn refresh_native_building_hp(
        &mut self,
        player: aoe_core::PlayerId,
        tech: Tech,
        researched: TechMask,
    ) {
        let world = &*self;
        let updates: Vec<_> = world
            .native_hp_targets(player, tech)
            .flat_map(|kind| {
                world
                    .player_buildings_of(player, kind)
                    .map(move |building| {
                        let base = world.building_base_stats(player, kind).0;
                        (
                            building.id,
                            world.building_hp_with_research(player, kind, base, researched),
                        )
                    })
            })
            .collect();
        for (id, hp) in updates {
            if let Some(building) = self.building_mut(id)
                && refresh_hit_points(building, hp)
            {
                self.vision.dirty_buildings.insert(id);
            }
        }
    }
}

/// Preserve damage taken. Incomplete buildings gain only the share of the
/// increase they have earned through construction.
pub(super) fn refresh_hit_points(b: &mut crate::GameBuilding, target: u16) -> bool {
    if target == b.max_hp {
        return false;
    }
    let change = i32::from(target) - i32::from(b.max_hp);
    b.max_hp = target;
    let earned = if b.is_complete() {
        change
    } else {
        (i64::from(change) * b.work_done as i64 / b.work_total.max(1) as i64) as i32
    };
    b.hp = (i32::from(b.hp) + earned).clamp(1, i32::from(target)) as u16;
    true
}

impl crate::GameWorld {
    /// Class bonuses for compact weapons. Full damage lists project the
    /// same commands directly onto each class in combat/damage/native.
    pub(crate) fn tech_attack_bonus(
        &self,
        kind: UnitKind,
        player: aoe_core::PlayerId,
        target: aoe_core::EntityId,
        class_bonus: u16,
    ) -> u16 {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        if researched == 0 {
            return 0;
        }
        let Some(class) = bonus_class(self.unit(target).map(|u| u.kind)) else {
            return 0;
        };
        extra_damage(
            self.stock_unit_effects(player, kind),
            researched,
            class,
            class_bonus,
        )
    }

    pub(crate) fn heated_shot_bonus(
        &self,
        player: aoe_core::PlayerId,
        tower: BuildingKind,
        attack: u16,
        target: aoe_core::EntityId,
    ) -> u16 {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        if researched == 0 || !self.unit(target).is_some_and(|u| u.kind.is_naval()) {
            return 0;
        }
        extra_damage(
            self.building_durability(player, tower),
            researched,
            16,
            attack,
        )
    }
}

fn bonus_class(unit: Option<UnitKind>) -> Option<i16> {
    match unit {
        None => Some(11),
        Some(kind) if kind.is_ram() => Some(17),
        Some(UnitKind::Spearman | UnitKind::Pikeman | UnitKind::Halberdier) => Some(27),
        _ => None,
    }
}

/// Check the same target classes and rounded damage as a compact weapon hit.
pub(crate) fn changes_compact_bonus(
    kind: UnitKind,
    rows: &[crate::civilisation::NativeUnitEffect],
    tech: Tech,
    before: u128,
    class: i16,
) -> bool {
    let changes = |base| {
        extra_damage(rows, before | tech.bit(), class, base)
            != extra_damage(rows, before, class, base)
    };
    (bonus_class(None) == Some(class)
        && BuildingKind::CODES
            .into_iter()
            .any(|target| changes(crate::unit_building_bonus(kind, target))))
        || UnitKind::CODES.into_iter().any(|target| {
            bonus_class(Some(target)) == Some(class) && changes(crate::class_bonus(kind, target))
        })
}

fn extra_damage(
    effects: &[crate::civilisation::NativeUnitEffect],
    researched: u128,
    class: i16,
    base: u16,
) -> u16 {
    let base = i64::from(base);
    let total = crate::civilisation::native_stat_value(
        effects,
        crate::civilisation::NativeUnitStat::Attack(class),
        researched,
        base * 100,
    );
    (total / 100 - base).clamp(0, i64::from(u16::MAX)) as u16
}

impl crate::GameWorld {
    /// Treadmill Crane: foundations take a sixth less work (rate x1.2); the
    /// share already built is kept. Foundations placed later start smaller.
    pub(super) fn speed_up_construction(
        &mut self,
        player: aoe_core::PlayerId,
        previous: u64,
        current: u64,
    ) {
        for id in self.player_building_ids(player) {
            if let Some(b) = self.economy.buildings.get_mut(&id)
                && !b.is_complete()
            {
                b.work_done = b.work_done.saturating_mul(previous) / current;
                b.work_total = (b.work_total.saturating_mul(previous) / current).max(1);
            }
        }
    }
}
