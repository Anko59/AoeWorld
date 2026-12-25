//! Effects of the generic technologies (cost/age data in `generic.rs`; the
//! mechanics and their limits are listed in docs/economy/generic-techs.md).
//! Every function takes the player's `researched` mask so hot paths (movement,
//! spawning, combat) never look a technology up through the world.
use super::{TECH_RULES, Tech, TechEffect, TechMask, TechTarget};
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

impl TechTarget {
    pub fn includes(self, kind: UnitKind) -> bool {
        match self {
            Self::Infantry => kind.is_infantry(),
            Self::Mounted => kind.is_mounted(),
            Self::Monk => kind == UnitKind::Monk,
            Self::Trade => matches!(kind, UnitKind::TradeCart | UnitKind::TradeCog),
        }
    }
}

type SpeedRows = Vec<(TechMask, TechTarget, u16)>;

fn speed_rows() -> &'static SpeedRows {
    static ROWS: std::sync::OnceLock<SpeedRows> = std::sync::OnceLock::new();
    ROWS.get_or_init(|| {
        TECH_RULES
            .iter()
            .filter_map(|r| match r.effect {
                TechEffect::UnitSpeed { target, percent } => Some((r.tech.bit(), target, percent)),
                _ => None,
            })
            .collect()
    })
}

/// Walking speed, in percent of the unit's base speed, with these technologies.
pub(crate) fn unit_speed_percent(kind: UnitKind, researched: TechMask) -> u16 {
    speed_rows()
        .iter()
        .filter(|(bit, target, _)| researched & bit != 0 && target.includes(kind))
        .fold(100, |total, (_, _, percent)| {
            (u32::from(total) * u32::from(*percent) / 100) as u16
        })
}

/// Trade units' speed with these technologies (Caravan). Trade units arrive
/// with the trade track, which multiplies its base speed by this.
pub fn trade_speed_percent(researched: TechMask) -> u16 {
    speed_rows()
        .iter()
        .filter(|(bit, target, _)| researched & bit != 0 && *target == TechTarget::Trade)
        .fold(100, |total, (_, _, percent)| {
            (u32::from(total) * u32::from(*percent) / 100) as u16
        })
}

/// Hit points added to every unit of `kind` by these technologies
/// (Bloodlines, Sanctity).
pub(crate) fn unit_hp_bonus(kind: UnitKind, researched: TechMask) -> u16 {
    if researched == 0 {
        return 0;
    }
    TECH_RULES
        .iter()
        .filter(|r| researched & r.tech.bit() != 0)
        .map(|r| match r.effect {
            TechEffect::UnitHp { target, hp } if target.includes(kind) => hp,
            _ => 0,
        })
        .sum()
}

const fn is_masonry_kind(kind: BuildingKind) -> bool {
    !matches!(kind, BuildingKind::Farm) && !kind.is_barrier()
}

/// Maximum hit points of a finished building. Masonry and Architecture each add
/// a tenth of the building's age-adjusted value. Fortified Wall adds 1920 HP
/// to Stone Walls and Hoardings adds 1000 HP to Castles.
pub fn building_max_hp(kind: BuildingKind, age: Age, researched: TechMask) -> u16 {
    building_hp_from_base(kind, kind.age_stats(age).0, researched)
}

pub(crate) fn building_hp_from_base(kind: BuildingKind, base: u16, researched: TechMask) -> u16 {
    let has = |t: Tech| researched & t.bit() != 0;
    let mut hp = base;
    if is_masonry_kind(kind) {
        hp = hp.saturating_add(base / 10 * u16::from(has(Tech::Masonry)));
        hp = hp.saturating_add(base / 10 * u16::from(has(Tech::Architecture)));
    }
    hp.saturating_add(match kind {
        BuildingKind::StoneWall if has(Tech::FortifiedWall) => 1920,
        BuildingKind::Castle if has(Tech::Hoardings) => 1000,
        _ => 0,
    })
}

/// Armour added to a building's base armour by these technologies (Masonry's
/// own point is applied by the combat code): Architecture +1/+1 and
/// Fortified Wall +4/+2.
pub(crate) fn building_armour_bonus(kind: BuildingKind, researched: TechMask) -> (i16, u16) {
    if researched == 0 {
        return (0, 0);
    }
    let has = |t: Tech| researched & t.bit() != 0;
    let mut bonus = (0, 0);
    if is_masonry_kind(kind) && has(Tech::Architecture) {
        bonus = (1, 1);
    }
    let (melee, pierce) = match kind {
        BuildingKind::StoneWall if has(Tech::FortifiedWall) => (4, 2),
        _ => (0, 0),
    };
    (bonus.0 + melee, bonus.1 + pierce)
}

/// Arrowslits adds one, two or three damage by tower tier.
pub(crate) fn tower_attack(kind: BuildingKind, base: u16, researched: TechMask) -> u16 {
    if researched & Tech::Arrowslits.bit() == 0 {
        return base;
    }
    base + match kind {
        BuildingKind::WatchTower => 1,
        BuildingKind::GuardTower => 2,
        BuildingKind::Keep => 3,
        _ => 0,
    }
}

/// Apply researched building replacements in prerequisite order.
pub(crate) fn researched_building_kind(
    mut kind: BuildingKind,
    researched: TechMask,
) -> BuildingKind {
    if kind.is_tower() {
        for tech in [Tech::GuardTower, Tech::Keep] {
            if researched & tech.bit() != 0
                && let TechEffect::UpgradeBuilding { from, to } = tech.rules().effect
                && kind == from
            {
                kind = to;
            }
        }
    }
    kind
}

/// Percent of the normal construction rate: Treadmill Crane.
pub fn build_speed_percent(researched: TechMask) -> u64 {
    if researched & Tech::TreadmillCrane.bit() != 0 {
        120
    } else {
        100
    }
}

/// Percent of the normal training rate of a military building: Conscription.
/// Siege Workshops are excluded.
pub fn training_speed_percent(building: BuildingKind, researched: TechMask) -> u64 {
    if researched & Tech::Conscription.bit() != 0
        && matches!(
            building,
            BuildingKind::Barracks
                | BuildingKind::ArcheryRange
                | BuildingKind::Stable
                | BuildingKind::Castle
        )
    {
        133
    } else {
        100
    }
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

    pub(super) fn refresh_building_hp(&mut self, player: aoe_core::PlayerId) {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let ages = [Age::Dark, Age::Feudal, Age::Castle, Age::Imperial];
        let hit_points = |kind, age| {
            let base = self.building_age_stats(player, kind, age).0;
            self.building_hp_with_research(player, kind, base, researched)
        };
        let hp = ages.map(|age| crate::BUILDING_RULES.map(|rule| hit_points(rule.kind, age)));
        let imported: std::collections::BTreeMap<_, _> = self
            .civilisation_rules(player)
            .into_iter()
            .flat_map(|rules| rules.imported_buildings())
            .map(|(kind, _)| (kind, ages.map(|age| hit_points(kind, age))))
            .collect();
        for id in self.player_building_ids(player) {
            let Some(b) = self.economy.buildings.get_mut(&id) else {
                continue;
            };
            if let Some(&target) = hp[b.age as usize]
                .get(b.kind as usize)
                .or_else(|| imported.get(&b.kind).map(|stats| &stats[b.age as usize]))
                && refresh_hit_points(b, target)
            {
                self.vision.dirty_buildings.insert(id);
            }
        }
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
    /// Attack bonus a technology adds to one blow of `kind` (owned by `player`)
    /// on `target`, on top of the class `class_bonus`: Arson (infantry +2 vs
    /// buildings), Sappers (villagers +15 vs buildings, +3 vs rams), Siege
    /// Engineers (siege +20% of its bonus vs buildings), Parthian Tactics
    /// (mounted archers +2 vs the spear line).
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
        let has = |t: Tech| researched & t.bit() != 0;
        if self.building(target).is_some() {
            let mut bonus = 0;
            if kind.is_infantry() && has(Tech::Arson) {
                bonus += 2;
            }
            if kind == UnitKind::Villager && has(Tech::Sappers) {
                bonus += 15;
            }
            if kind.is_siege() && has(Tech::SiegeEngineers) {
                bonus += class_bonus / 5;
            }
            return bonus;
        }
        let Some(victim) = self.unit(target).map(|u| u.kind) else {
            return 0;
        };
        let mut bonus = 0;
        if kind == UnitKind::Villager && victim.is_ram() && has(Tech::Sappers) {
            bonus += 3;
        }
        if kind.is_mounted_archer()
            && matches!(
                victim,
                UnitKind::Spearman | UnitKind::Pikeman | UnitKind::Halberdier
            )
            && has(Tech::ParthianTactics)
        {
            bonus += 2;
        }
        bonus
    }

    /// Heated Shot: Towers +125% attack and Castles +4 attack against ships.
    pub(crate) fn heated_shot_bonus(
        &self,
        player: aoe_core::PlayerId,
        tower: BuildingKind,
        attack: u16,
        target: aoe_core::EntityId,
    ) -> u16 {
        if !self.has_researched(player, Tech::HeatedShot)
            || !self.unit(target).is_some_and(|u| u.kind.is_naval())
        {
            return 0;
        }
        match tower {
            kind if kind.is_tower() => attack * 5 / 4,
            BuildingKind::Castle | BuildingKind::Dock => 4,
            _ => 0,
        }
    }
}

impl crate::GameWorld {
    /// Conscription: queued military training finishes 33% sooner; the share
    /// already done is kept.
    pub(super) fn speed_up_training(&mut self, player: aoe_core::PlayerId) {
        for id in self.player_building_ids(player) {
            let Some(b) = self.economy.buildings.get_mut(&id) else {
                continue;
            };
            if training_speed_percent(b.kind, Tech::Conscription.bit()) == 100 {
                continue;
            }
            for entry in b
                .production_queue
                .iter_mut()
                .filter(|entry| entry.kind.unit().is_some())
            {
                entry.progress_ticks = entry.progress_ticks * 100 / 133;
                entry.total_ticks = (entry.total_ticks * 100 / 133).max(1);
            }
        }
    }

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
