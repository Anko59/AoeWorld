//! Blows of a held battle (`combat/office`): a fighter's own weapon, armour,
//! class bonuses, research and elevation, struck without a projectile and
//! folded `blows` at a time, through the ordinary hit, death and statistics.
use super::{HitPower, TargetClasses, Weapon};
use crate::GameWorld;
use crate::game_world::combat::{table, unit_combat};
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// The hit `attacker` lands on `target`, counted `blows` times.
    fn held_power(
        &self,
        attacker: EntityId,
        target: EntityId,
        blows: u16,
    ) -> Option<(HitPower, PlayerId)> {
        let unit = self.unit(attacker)?;
        let stats = self.unit_stats(attacker).unwrap_or(*unit_combat(unit.kind));
        let class_bonus = self.unit_damage_bonus(stats.kind, target);
        let bonus =
            class_bonus + self.tech_attack_bonus(stats.kind, unit.player, target, class_bonus);
        let researched = self.player_economy(unit.player).map_or(0, |p| p.researched);
        let power = HitPower {
            attack: stats.attack,
            bonus,
            kind: stats.attack_kind,
            elevation: true,
            weapon: Some(Weapon::Unit(stats.kind, researched)),
            area_hundredths: None,
            blows,
            held: true,
        };
        Some((power, unit.player))
    }

    /// Quarter points one blow of `attacker` takes off the unit `target`.
    pub(in crate::game_world::combat) fn held_blow(
        &self,
        attacker: EntityId,
        target: EntityId,
    ) -> Option<u64> {
        let (power, player) = self.held_power(attacker, target, 1)?;
        let victim = self.unit(target)?;
        let (melee, pierce) = self.unit_armour(target).unwrap_or_default();
        let raw = self
            .class_damage(
                player,
                target,
                &power,
                TargetClasses::Unit(victim.player, victim.kind),
                melee,
                pierce,
            )
            .unwrap_or_else(|| {
                table::damage_components(power.attack, power.kind, melee, pierce, power.bonus)
            });
        Some(self.blow_quarters(attacker, target, raw, &power))
    }

    /// `blows` blows of `attacker` on `target`, dealt as one hit.
    pub(in crate::game_world::combat) fn held_strike(
        &mut self,
        attacker: EntityId,
        target: EntityId,
        blows: u16,
        changed: &mut Vec<EntityId>,
    ) {
        if let Some((power, player)) = self.held_power(attacker, target, blows) {
            self.resolve_damage((attacker, player), target, power, changed);
        }
    }
}
