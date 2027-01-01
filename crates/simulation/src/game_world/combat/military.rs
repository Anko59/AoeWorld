//! Feudal class subset and researched combat stats. DE sources: docs/military.md.
use super::{BuildingAttack, DamageKind, UnitCombat, building_combat, unit_combat};
use crate::{BuildingKind, GameWorld, Tech, UnitKind};
use aoe_core::{EntityId, PlayerId};

pub fn researched_stats(kind: UnitKind, feudal: bool, researched: u128) -> UnitCombat {
    apply_research_stats(*unit_combat(kind), feudal, researched)
}

pub fn apply_research_stats(s: UnitCombat, feudal: bool, researched: u128) -> UnitCombat {
    crate::civilisation::CivilisationRules::public().project_stock(
        s,
        researched | if feudal { Tech::FeudalAge.bit() } else { 0 },
    )
}

pub fn class_bonus(attacker: UnitKind, victim: UnitKind) -> u16 {
    super::classes::unit_bonus(attacker, victim)
}

impl BuildingAttack {
    pub(crate) fn project(
        self,
        effects: &[crate::civilisation::NativeUnitEffect],
        researched: u128,
    ) -> Self {
        use crate::civilisation::{NativeUnitStat, native_stat_value};
        let mut s = self;
        if researched != 0 {
            let value = |stat, base| native_stat_value(effects, stat, researched, base);
            if s.kind == DamageKind::Pierce {
                s.attack = (value(NativeUnitStat::Attack(3), i64::from(s.attack) * 100) / 100)
                    .clamp(0, i64::from(u16::MAX)) as u16;
            }
            s.min_range = (value(NativeUnitStat::MinimumRange, i64::from(s.min_range) * 100) / 100)
                .clamp(0, 64) as u8;
            s.range =
                (value(NativeUnitStat::Range, i64::from(s.range) * 100) / 100).clamp(0, 64) as u8;
            s.period_centiseconds =
                value(NativeUnitStat::Reload, i64::from(s.period_centiseconds)).max(1) as u32;
        }
        s
    }
}

impl GameWorld {
    pub fn unit_stats(&self, id: EntityId) -> Option<UnitCombat> {
        self.unit(id).map(|unit| self.unit_state_stats(&unit))
    }
    /// Also for a unit that is garrisoned or follows its rank.
    pub fn unit_state_stats(&self, unit: &crate::GameUnit) -> UnitCombat {
        let economy = self.economy.players.get(&unit.player);
        let researched = economy.map_or(0, |p| p.researched);
        let mut stats = self.researched_unit_combat(
            unit.player,
            unit.kind,
            economy.is_some_and(|p| p.age >= crate::Age::Feudal),
            researched,
        );
        if !self.economy.team_stats.is_empty() {
            stats.range = self
                .team_stat(
                    unit.player,
                    unit.kind,
                    crate::civilisation::NativeUnitStat::Range,
                    i32::from(stats.range),
                )
                .clamp(0, 64) as u8;
        }
        stats.los = self.team_sight(unit.player, unit.kind, stats.los);
        stats
    }

    /// The hit points a Captain of this seat has in full.
    pub(in crate::game_world) fn captain_hit_points(&self, player: PlayerId) -> u16 {
        let economy = self.economy.players.get(&player);
        let kind = crate::UnitKind::Captain;
        let feudal = economy.is_some_and(|p| p.age >= crate::Age::Feudal);
        let researched = economy.map_or(0, |p| p.researched);
        self.researched_unit_combat(player, kind, feudal, researched)
            .hp
    }

    pub fn building_attack(&self, player: PlayerId, kind: BuildingKind) -> Option<BuildingAttack> {
        let s = if let Some(base) = self.building_baseline(player, kind) {
            base.attack?
        } else if kind == BuildingKind::TownCenter {
            // The firepower calculation supplies zero arrows without a garrison.
            BuildingAttack {
                attack: 5,
                kind: DamageKind::Pierce,
                min_range: 0,
                range: 6,
                period_centiseconds: 200,
            }
        } else {
            building_combat(kind).attack?
        };
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        Some(s.project(self.building_durability(player, kind), researched))
    }
    /// Coarse seat reports may miss a building the firing soldier sees.
    /// Keep the formation's sight decision through approach and launch.
    pub(super) fn firing_target_visible(
        &self,
        player: PlayerId,
        attacker: EntityId,
        target: EntityId,
    ) -> bool {
        if self.target_visible_to(player, target) {
            return true;
        }
        if self.vision.human_seats.is_empty() || self.vision.human_seats.contains(&player) {
            return false;
        }
        let Some(b) = self.building(target).filter(|b| !b.is_unstarted()) else {
            return false;
        };
        let Some(u) = self.unit(attacker) else {
            return false;
        };
        self.unit_observer(&u).is_some_and(|(_, _, los)| {
            let sight = i64::from(los) * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
            super::tick::Goal::Building(b.footprint).distance_squared(u.position) <= sight * sight
        })
    }

    pub(crate) fn target_visible_to(&self, player: PlayerId, target: EntityId) -> bool {
        if let Some(u) = self.unit(target) {
            return self.unit_visible_to(player, u.id);
        }
        if let Some(a) = self.animal(target) {
            return self.visibility(player, a.position.tile_floor())
                == crate::TileVisibility::Visible;
        }
        self.building_entity_visible_to(player, target)
    }
}
