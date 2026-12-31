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
    let base = kind.age_stats(age).0;
    let effects = crate::civilisation::CivilisationRules::public().building_durability(kind);
    let hp = crate::civilisation::native_stat_value(
        effects,
        crate::civilisation::NativeUnitStat::HitPoints,
        researched,
        i64::from(base) * 100,
    );
    ((hp + 50) / 100).clamp(1, i64::from(u16::MAX)) as u16
}

/// Percent of the normal construction rate: Treadmill Crane.
pub fn build_speed_percent(researched: TechMask) -> u64 {
    if researched & Tech::TreadmillCrane.bit() != 0 {
        120
    } else {
        100
    }
}

pub fn training_speed_percent(building: BuildingKind, researched: TechMask) -> u64 {
    let factor = crate::civilisation::CivilisationRules::public()
        .personal_queue_factor(building, None, researched);
    (1_000_000 + u64::from(factor) / 2) / u64::from(factor)
}

/// Market commission in ten-thousandths: 30%, 15% with Guilds.
pub fn market_commission_permyriad(base: u16, researched: TechMask) -> u16 {
    if researched & Tech::Guilds.bit() != 0 {
        base / 2
    } else {
        base
    }
}

/// Tribute fee in ten-thousandths: 30%, 20% with Coinage, none with Banking.
/// Tribute is not a game command yet; this is the rule the command will use.
pub fn tribute_fee_permyriad(researched: TechMask) -> u16 {
    if researched & Tech::Banking.bit() != 0 {
        0
    } else if researched & Tech::Coinage.bit() != 0 {
        2000
    } else {
        3000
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
        let hp = [Age::Dark, Age::Feudal, Age::Castle, Age::Imperial].map(|age| {
            self.building_hp_with_research(
                player,
                to,
                self.building_age_stats(player, to, age).0,
                researched,
            )
        });
        for &id in &ids {
            let upkeep = self.end_upkeep(id);
            if let Some(building) = self.economy.buildings.get_mut(&id) {
                building.kind = to;
                refresh_hit_points(building, hp[building.age as usize]);
                self.vision.dirty_buildings.insert(id);
                let footprint = building.footprint;
                self.land_building_changed(id);
                self.steward_building_removed(id, player, footprint);
                self.steward_site_added(id, player, to, footprint);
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
                        let base = world.building_age_stats(player, kind, building.age).0;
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
        let class = if self.building(target).is_some() {
            11
        } else {
            match self.unit(target).map(|u| u.kind) {
                Some(kind) if kind.is_ram() => 17,
                Some(UnitKind::Spearman | UnitKind::Pikeman | UnitKind::Halberdier) => 27,
                _ => return 0,
            }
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
    pub(super) fn speed_up_construction(&mut self, player: aoe_core::PlayerId) {
        for id in self.player_building_ids(player) {
            if let Some(b) = self.economy.buildings.get_mut(&id)
                && !b.is_complete()
            {
                b.work_done = b.work_done * 100 / 120;
                b.work_total = (b.work_total * 100 / 120).max(1);
            }
        }
    }
}
