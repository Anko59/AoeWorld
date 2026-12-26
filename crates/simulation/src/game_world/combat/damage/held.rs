//! Blows of a held battle (`combat/office`): a fighter's own weapon, armour,
//! class bonuses, research and elevation, struck without a projectile and
//! folded `blows` at a time, through the ordinary hit, death and statistics.
use super::blast::BlastImpact;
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
            kind: if stats.kind.is_artillery() {
                Self::artillery_damage_kind(Some(stats.kind))
            } else {
                stats.attack_kind
            },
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
        let Some(victim) = self.unit(target) else {
            let raw = self.building_raw(player, target, &power);
            // Armour can absorb the raw hit. Detailed combat still applies
            // the minimum damage in blow_quarters, including against houses.
            return Some(self.blow_quarters(attacker, target, raw, &power));
        };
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
            let splash = self.held_splash(attacker, target, power);
            let stone = Self::held_stone_radius(&power)
                .filter(|_| splash.is_none())
                .zip(self.attack_goal(target, player).map(|goal| goal.centre()));
            self.resolve_damage((attacker, player), target, power, changed);
            if let Some(splash) = splash {
                self.resolve_native_area(splash, changed);
            } else if let Some((radius, centre)) = stone {
                let source = (attacker, player);
                self.held_stone_splash(source, target, centre, radius, power, changed);
            }
        }
    }

    /// The area of the blows of a fighter with a splash weapon, as the
    /// watched model deals it (`resolve_unit_hit`): around the struck unit's
    /// hull, for every body there at the time of the round, so the share of
    /// the opposing group it reaches follows how densely it stands. One
    /// area per fold of `blows` blows, not one per blow, and a search only
    /// for fighters that have a splash at all.
    fn held_splash(
        &self,
        attacker: EntityId,
        target: EntityId,
        power: HitPower,
    ) -> Option<BlastImpact> {
        let Some(Weapon::Unit(kind, researched)) = power.weapon else {
            return None;
        };
        let player = self.unit(attacker)?.player;
        let blast = self
            .native_blast_at(player, kind, researched)
            .filter(|blast| blast.active())?;
        let centre = self.attack_goal(target, player)?.centre();
        Some(BlastImpact {
            source: (attacker, player),
            primary_target: Some(target),
            centre,
            blast,
            power,
            projectile: false,
        })
    }

    /// Damage of one blow of `power` on the building `target`, before
    /// elevation: its age armour, civilisation baseline, durability research,
    /// masonry and class bonuses. Zero when it is gone.
    pub(super) fn building_raw(
        &self,
        attacker_player: PlayerId,
        target: EntityId,
        power: &HitPower,
    ) -> u16 {
        let Some(building) = self.building(target) else {
            return 0;
        };
        let mut armour = table::age_armour(building.kind, building.age);
        if let Some(base) = self.building_baseline(building.player, building.kind) {
            let generic = table::age_armour(building.kind, building.kind.rules().age);
            armour.melee_armour = base.melee_armour + armour.melee_armour - generic.melee_armour;
            armour.pierce_armour = (i32::from(base.pierce_armour) + i32::from(armour.pierce_armour)
                - i32::from(generic.pierce_armour))
            .clamp(0, i32::from(u16::MAX)) as u16;
        }
        let researched = self
            .player_economy(building.player)
            .map_or(0, |p| p.researched);
        use crate::civilisation::NativeUnitStat::Armour;
        let durability = self.building_durability(building.player, building.kind);
        let effects = if durability
            .iter()
            .any(|effect| matches!(effect.stat, Armour(_)) && researched & effect.tech.bit() != 0)
        {
            durability
        } else {
            &[]
        };
        if !effects.is_empty() {
            let terms = crate::civilisation::DamageEffects::projected(effects, researched);
            armour.melee_armour = terms
                .class(Armour(4), armour.melee_armour, None)
                .clamp(i32::from(i16::MIN), i32::from(i16::MAX))
                as i16;
            armour.pierce_armour = terms
                .class(
                    Armour(3),
                    armour.pierce_armour.min(i16::MAX as u16) as i16,
                    None,
                )
                .clamp(0, i32::from(u16::MAX)) as u16;
        }
        let masonry = self.building_has_masonry(&building);
        let (research_melee, research_pierce) = crate::game_world::research::building_armour_bonus(
            building.kind,
            self.building_modifiers(building.player, building.kind, researched),
        );
        let melee = armour
            .melee_armour
            .saturating_add(i16::from(masonry) + research_melee);
        let pierce = armour
            .pierce_armour
            .saturating_add(u16::from(masonry) + research_pierce);
        self.class_damage(
            attacker_player,
            target,
            power,
            TargetClasses::Building(building.player, building.kind, masonry, effects, researched),
            melee,
            pierce,
        )
        .unwrap_or_else(|| {
            table::damage_components(power.attack, power.kind, melee, pierce, power.bonus)
        })
    }
}
