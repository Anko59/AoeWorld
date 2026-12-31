//! Combat and service lookups for entities already on the map. A conversion
//! may leave the receiving player with a type they cannot produce. Keep its
//! baseline, but apply only research shared by both seats.
use super::{BuildingBaseline, ImportedUnit, NativeUnitEffect, NativeUnitStat};
use crate::game_world::combat;
use crate::{Age, BuildingKind, GameWorld, UnitCombat, UnitKind};
use aoe_core::PlayerId;

/// Which signed armour and attack entries still need research applied.
/// The displayed principal attack may already include launch-time research,
/// while additional damage classes always start at the listed value.
#[derive(Clone, Copy)]
pub(crate) struct DamageEffects<'a> {
    pub changes: &'a [NativeUnitEffect],
    pub researched: u128,
    projected_primary: bool,
}

impl<'a> DamageEffects<'a> {
    pub(crate) fn projected(changes: &'a [NativeUnitEffect], researched: u128) -> Self {
        Self {
            changes,
            researched,
            projected_primary: true,
        }
    }

    pub(crate) fn class(self, stat: NativeUnitStat, listed: i16, projected: Option<i32>) -> i32 {
        if self.projected_primary
            && let Some(value) = projected
        {
            return value;
        }
        (super::effects::value(self.changes, stat, self.researched, i64::from(listed) * 100) / 100)
            as i32
    }
}

impl GameWorld {
    pub(crate) fn base_unit_stats(&self, player: PlayerId, kind: UnitKind) -> &UnitCombat {
        self.entity_rules(player, kind)
            .and_then(|rules| rules.unit(kind))
            .unwrap_or_else(|| crate::unit_combat(kind))
    }

    /// Converted units retain their unit identity even if the receiving
    /// civilisation cannot produce that line itself.
    pub(crate) fn imported_unit_stats(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> Option<&ImportedUnit> {
        self.imported_unit_with_research(player, kind, 0)
            .map(|(row, _)| row)
    }

    /// Converted units retain their roster stats. Only shared built-in research
    /// applies to foreign kinds, since imported technology slots can name
    /// different technologies in different civilisations.
    pub(crate) fn imported_unit_with_research(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> Option<(&ImportedUnit, u128)> {
        let rules = self.entity_rules(player, kind)?;
        let row = rules.imported_unit(kind)?;
        let local = self
            .civilisation_rules(player)
            .is_some_and(|own| std::ptr::eq(own, rules));
        Some((
            row,
            if local {
                researched
            } else {
                researched & super::BUILT_IN_TECHS
            },
        ))
    }

    /// The order and service key of an upgraded site stay stable. A wall
    /// keeps joining its neighbours and a dock keeps its production queue.
    pub(crate) fn site_actor(&self, player: PlayerId, kind: BuildingKind) -> BuildingKind {
        let Some(rules) = self.civilisation_rules(player) else {
            return kind;
        };
        let steps = rules.building_upgrades();
        if !steps.iter().any(|step| step.from == kind) {
            return kind;
        }
        let mask = self.player_economy(player).map_or(0, |row| row.researched);
        crate::civilisation::BuildingUpgrade::resolve(kind, mask, steps)
    }

    pub(crate) fn building_baseline(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> Option<BuildingBaseline> {
        let kind = self.site_actor(player, kind);
        self.entity_building_rules(player, kind)?.building(kind)
    }

    pub(crate) fn building_age_stats(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        age: Age,
    ) -> (u16, u8) {
        let kind = self.site_actor(player, kind);
        let rules = self
            .entity_building_rules(player, kind)
            .unwrap_or_else(|| self.research_rules(player));
        let base = rules.building(kind);
        let definition = kind.rules();
        let hp = base.map_or(definition.max_hp, |row| row.hp);
        let los = base.map_or(definition.los, |row| row.los);
        if kind.is_imported() {
            return (hp, los);
        }
        // Where a command owns a stat, its age transition is already applied
        // by the HP or sight projection. Only add the other record deltas.
        let effects = rules.building_durability(kind);
        let mut hp_delta = 0;
        let mut los_delta = 0;
        for (old, new, tech) in [
            (Age::Dark, Age::Feudal, crate::Tech::FeudalAge),
            (Age::Feudal, Age::Castle, crate::Tech::CastleAge),
            (Age::Castle, Age::Imperial, crate::Tech::ImperialAge),
        ] {
            if new <= definition.age || new > age {
                continue;
            }
            let before = kind.age_stats(old);
            let after = kind.age_stats(new);
            let commanded = |stat| {
                effects
                    .iter()
                    .any(|effect| effect.tech == tech && effect.stat == stat)
            };
            if !commanded(NativeUnitStat::HitPoints) {
                hp_delta += i64::from(after.0) - i64::from(before.0);
            }
            if !commanded(NativeUnitStat::LineOfSight) {
                los_delta += i32::from(after.1) - i32::from(before.1);
            }
        }
        (
            (i64::from(hp) + rules.building_age_hp_delta(kind, hp_delta)).clamp(1, 60_000) as u16,
            (i32::from(los) + los_delta).clamp(0, 64) as u8,
        )
    }

    pub(crate) fn damage_effects(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> DamageEffects<'_> {
        if let Some((row, known)) = self.imported_unit_with_research(player, kind, researched) {
            return DamageEffects {
                changes: &row.stat_effects,
                researched: known,
                projected_primary: false,
            };
        }
        DamageEffects::projected(self.stock_unit_effects(player, kind), researched)
    }

    pub(in crate::game_world::civilisation) fn entity_rules(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> Option<&super::super::CivilisationRules> {
        if crate::UNIT_COMBAT.get(kind as usize).is_some() {
            return self.civilisation_rules(player);
        }
        self.owner_or_source(player, |rules| rules.unit(kind).is_some())
    }

    pub(super) fn entity_building_rules(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> Option<&super::super::CivilisationRules> {
        if crate::BUILDING_RULES.get(kind as usize).is_some() {
            return self.civilisation_rules(player);
        }
        self.owner_or_source(player, |rules| rules.building(kind).is_some())
    }

    fn owner_or_source(
        &self,
        player: PlayerId,
        defines: impl Fn(&super::super::CivilisationRules) -> bool,
    ) -> Option<&super::super::CivilisationRules> {
        self.civilisation_rules(player)
            .filter(|rules| defines(rules))
            .or_else(|| {
                self.economy
                    .civilisations
                    .iter()
                    .flatten()
                    .map(|seat| &seat.rules)
                    .find(|rules| defines(rules))
            })
    }

    pub(crate) fn researched_unit_combat(
        &self,
        player: PlayerId,
        kind: UnitKind,
        feudal: bool,
        researched: u128,
    ) -> UnitCombat {
        if let Some((row, known)) = self.imported_unit_with_research(player, kind, researched) {
            return row.researched_combat(known);
        }
        let known = researched
            | if feudal {
                crate::Tech::FeudalAge.bit()
            } else {
                0
            };
        self.stock_unit_combat(player, known, *self.base_unit_stats(player, kind))
    }

    /// Just the speed terms on the movement path. The profile lookup and
    /// research mask are shared with the full combat view.
    pub(crate) fn researched_speed(
        &self,
        player: Option<PlayerId>,
        kind: UnitKind,
        feudal: bool,
        researched: u128,
    ) -> Option<u32> {
        if let Some((row, known)) =
            player.and_then(|owner| self.imported_unit_with_research(owner, kind, researched))
        {
            return row.combat.speed_hundredths.map(|speed| {
                super::effects::value(
                    &row.stat_effects,
                    NativeUnitStat::Speed,
                    known,
                    i64::from(speed),
                )
                .max(0) as u32
            });
        }
        let stats = player.map_or_else(
            || crate::unit_combat(kind),
            |owner| self.base_unit_stats(owner, kind),
        );
        let mut speed = stats.speed_hundredths.or_else(|| {
            (kind == UnitKind::FishingShip).then_some(combat::FISHING_SHIP_SPEED_HUNDREDTHS)
        })?;
        let researched = researched
            | if feudal {
                crate::Tech::FeudalAge.bit()
            } else {
                0
            };
        if researched != 0
            && let Some(owner) = player
        {
            speed = super::effects::value(
                self.stock_unit_effects(owner, kind),
                NativeUnitStat::Speed,
                researched,
                i64::from(speed),
            )
            .max(0) as u32;
        }
        Some(speed)
    }

    pub(crate) fn armed(&self, player: PlayerId, kind: UnitKind) -> bool {
        let code = kind as usize;
        if let Some(seat) = self
            .economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            && seat.rules.unit_available(kind)
        {
            return seat.armed[code / 64] & (1_u64 << (code % 64)) != 0;
        }
        // Conversion to a player without this line.
        self.base_unit_stats(player, kind).attack > 0
    }

    pub(crate) fn autonomous_kind(&self, player: PlayerId, kind: UnitKind) -> bool {
        kind != UnitKind::Villager && self.armed(player, kind)
    }

    pub(crate) fn has_unit_definition(&self, player: PlayerId, kind: UnitKind) -> bool {
        crate::UNIT_COMBAT.get(kind as usize).is_some()
            || self.imported_unit_stats(player, kind).is_some()
    }

    pub(crate) fn unit_projectile(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> Option<(super::ImportedProjectile, combat::DamageKind)> {
        let row = self.imported_unit_stats(player, kind)?;
        Some((row.projectile?, row.combat.attack_kind))
    }

    pub(crate) fn building_projectile(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> Option<(super::ImportedProjectile, combat::DamageKind)> {
        let row = self.imported_building_stats(player, self.site_actor(player, kind))?;
        Some((row.projectile?, row.baseline.attack?.kind))
    }

    pub(crate) fn base_minimum_range(&self, player: PlayerId, kind: UnitKind) -> i64 {
        self.imported_unit_stats(player, kind).map_or_else(
            || {
                i64::from(self.base_unit_stats(player, kind).min_range)
                    * combat::MELEE_RANGE_SUBUNITS
            },
            |row| i64::from(row.range_hundredths[0]) * combat::MELEE_RANGE_SUBUNITS / 100,
        )
    }

    pub fn attack_windup(&self, player: PlayerId, kind: UnitKind) -> Option<u64> {
        self.unit_timing(player, kind)
            .and_then(|timing| timing.windup_millis.map(u64::from))
            .or_else(|| combat::native_attack_windup_millis(kind))
    }

    fn unit_timing(&self, player: PlayerId, kind: UnitKind) -> Option<super::super::UnitTiming> {
        self.entity_rules(player, kind)?.unit_timing(kind)
    }

    pub(crate) fn death_duration(&self, player: PlayerId, kind: UnitKind) -> u64 {
        match kind {
            kind if let Some(millis) = self
                .unit_timing(player, kind)
                .and_then(|timing| timing.death_millis) =>
            {
                u64::from(millis)
            }
            crate::UnitKind::Villager | crate::UnitKind::Engineer => 1500_u64,
            crate::UnitKind::Scout => 1900,
            crate::UnitKind::Militia => 1000,
            crate::UnitKind::ManAtArms => 1100,
            crate::UnitKind::Archer | crate::UnitKind::Skirmisher | crate::UnitKind::Spearman => {
                1000
            }
            kind if kind.is_naval() => 0,
            crate::UnitKind::Knight
            | crate::UnitKind::LightCavalry
            | crate::UnitKind::Cavalier
            | crate::UnitKind::Paladin
            | crate::UnitKind::Hussar
            | crate::UnitKind::CamelRider
            | crate::UnitKind::HeavyCamelRider
            | crate::UnitKind::CavalryArcher
            | crate::UnitKind::HeavyCavalryArcher => 1850,
            crate::UnitKind::BatteringRam
            | crate::UnitKind::CappedRam
            | crate::UnitKind::SiegeRam => 1200,
            _ => 1000,
        }
    }
}

impl GameWorld {
    pub(crate) fn researched_sight(
        &self,
        player: PlayerId,
        kind: UnitKind,
        feudal: bool,
        researched: u128,
    ) -> u8 {
        match kind {
            kind if let Some(sight) = self.unit_sight_override(player, kind, researched) => sight,
            kind => {
                let base = self.base_unit_stats(player, kind).los;
                let researched = researched
                    | if feudal {
                        crate::Tech::FeudalAge.bit()
                    } else {
                        0
                    };
                self.stock_unit_sight(player, kind, researched, base)
            }
        }
    }
}
