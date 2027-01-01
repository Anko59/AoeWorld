//! Post-armour elevation and exact quarter-point health, shared by all hits.
use super::{DamageKind, HitRecord, Projectile};
use crate::GameWorld;
use crate::game_world::match_statistics::{BattleImpact, Credit, Death};
mod blast;
mod held;
mod held_stone;
mod native;
mod ranks;
mod reflect;
#[cfg(test)]
mod tests;
use aoe_core::{EntityId, PlayerId, Tick};
use blast::BlastImpact;
use native::{TargetClasses, Weapon};

#[derive(Clone, Copy)]
struct HitPower {
    attack: u16,
    bonus: u16,
    kind: DamageKind,
    elevation: bool,
    weapon: Option<Weapon>,
    area_hundredths: Option<i32>,
    /// Number of individual swings, stones or shafts at launch.
    blows: u16,
    /// A held battle's blow: the battle, not the hit, picks the next target.
    held: bool,
}

impl GameWorld {
    pub(in crate::game_world) fn resolve_hit(
        &mut self,
        source: (EntityId, PlayerId),
        target: EntityId,
        attack: u16,
        bonus: u16,
        kind: DamageKind,
        changed: &mut Vec<EntityId>,
    ) {
        self.resolve_damage(
            source,
            target,
            HitPower {
                attack,
                bonus,
                kind,
                elevation: true,
                weapon: None,
                area_hundredths: None,
                blows: 1 + self.ranks.count(source.0) as u16,
                held: false,
            },
            changed,
        );
    }

    pub(super) fn resolve_unit_hit(
        &mut self,
        source: (EntityId, PlayerId),
        target: EntityId,
        stats: super::UnitCombat,
        bonus: u16,
        changed: &mut Vec<EntityId>,
    ) {
        let researched = self.player_economy(source.1).map_or(0, |p| p.researched);
        let power = HitPower {
            attack: stats.attack,
            bonus,
            kind: stats.attack_kind,
            elevation: true,
            weapon: Some(Weapon::Unit(stats.kind, researched)),
            area_hundredths: None,
            blows: 1 + self.ranks.count(source.0) as u16,
            held: false,
        };
        let splash = self
            .native_blast_at(source.1, stats.kind, researched)
            .filter(|blast| blast.active())
            .and_then(|blast| {
                let centre = self.attack_goal(target, source.1)?.centre();
                Some(BlastImpact {
                    source,
                    primary_target: Some(target),
                    centre,
                    blast,
                    power,
                    projectile: false,
                })
            });
        self.resolve_damage(source, target, power, changed);
        if let Some(splash) = splash {
            self.resolve_native_area(splash, changed);
        }
    }

    pub(super) fn resolve_projectile_hit(&mut self, p: Projectile, changed: &mut Vec<EntityId>) {
        self.resolve_damage(
            (p.attacker, p.player),
            p.target,
            HitPower {
                attack: p.attack,
                bonus: p.bonus,
                kind: p.damage_kind(),
                elevation: !p.secondary,
                weapon: p
                    .source
                    .map(|kind| Weapon::Unit(kind, p.native.map_or(0, |(_, _, techs)| techs)))
                    .or_else(|| p.building.map(|kind| Weapon::Building(kind, p.secondary))),
                area_hundredths: None,
                blows: p.kind.shots(),
                held: false,
            },
            changed,
        );
    }

    fn combat_height(&self, id: EntityId) -> Option<i16> {
        let crate::terrain::Terrain::Map { generator, .. } = &self.terrain else {
            return Some(0);
        };
        let tile = self
            .unit(id)
            .filter(|u| u.hp > 0)
            .map(|u| u.position.tile_floor())
            .or_else(|| {
                self.building(id).filter(|b| b.hp > 0).map(|b| {
                    super::tick::Goal::Building(b.footprint)
                        .centre()
                        .tile_floor()
                })
            })
            .or_else(|| {
                self.animal(id)
                    .filter(|a| a.hp > 0)
                    .map(|a| a.position.tile_floor())
            })?;
        // The prepared walk cell holds the same level at no terrain cost; a full
        // tile composition per impact cost a battle hundreds of milliseconds.
        generator
            .walk_at_with_cancel(tile, &|| false)
            .ok()
            .flatten()
            .map(|cell| cell.game_height_level)
    }

    /// Quarter points a hit of `raw` damage takes off `target`, all its
    /// blows together. DE multiplies total damage, not attack, and applies
    /// the minimum last. Only living primary shooters contribute elevation.
    fn blow_quarters(
        &self,
        attacker: EntityId,
        target: EntityId,
        raw: u16,
        power: &HitPower,
    ) -> u64 {
        let fixed = power.area_hundredths.filter(|&amount| amount < 0);
        let factor = if power.elevation && fixed.is_none() && self.terrain.has_map_navigation() {
            match (self.combat_height(attacker), self.combat_height(target)) {
                (Some(a), Some(v)) => match a.cmp(&v) {
                    std::cmp::Ordering::Greater => 5,
                    std::cmp::Ordering::Less => 3,
                    std::cmp::Ordering::Equal => 4,
                },
                _ => 4,
            }
        } else {
            4
        };
        let damage = match power.area_hundredths {
            Some(area) if area < 0 => (u64::from(area.unsigned_abs()) * 4 / 100).max(1),
            Some(area) => (u64::from(raw) * factor * area as u64 / 100).max(4),
            None => (u64::from(raw) * factor).max(4),
        };
        damage * u64::from(power.blows.max(1))
    }

    fn apply_combat_damage(
        &mut self,
        source: (EntityId, PlayerId),
        target: EntityId,
        victim: Option<PlayerId>,
        hp: u16,
        raw: u16,
        power: &HitPower,
    ) -> u16 {
        let (attacker, player) = source;
        let damage = self.blow_quarters(attacker, target, raw, power);
        let quarter = if target.0 >= crate::game_world::wildlife::HERD_RECRUIT_ID_START {
            let Some(quarter) = self.animal_hp_quarters_mut(target) else {
                return hp;
            };
            quarter
        } else {
            &mut self.combat.hp_quarters[target.0 as usize]
        };
        let before = u32::from(hp) * 4 + u32::from(*quarter);
        let left = before.saturating_sub(damage.min(u64::from(u32::MAX)) as u32);
        let hp = (left / 4) as u16;
        *quarter = if hp == 0 { 0 } else { (left % 4) as u8 };
        let after = u32::from(hp) * 4 + u32::from(*quarter);
        if let Some(victim) = victim
            && before > after
            && (power.area_hundredths.is_none() || !self.spared(player, victim))
        {
            self.diplomacy
                .record_hostile_damage(player, victim, self.tick.0);
            // Contact detonations use resolve_hit without a weapon profile.
            if matches!(power.weapon, Some(Weapon::Unit(kind, _)) if kind.is_naval())
                || (power.weapon.is_none()
                    && self.unit(attacker).is_some_and(|u| u.kind.is_demolition()))
            {
                self.combat.telemetry.naval_weapon_hits += 1;
            }
        }
        self.observe_damage(attacker, target, before - after);
        self.tally_damage(attacker, target, before - after);
        hp
    }

    /// Both melee and tower arrows share armour, death and retaliation logic.
    fn resolve_damage(
        &mut self,
        source: (EntityId, PlayerId),
        target: EntityId,
        power: HitPower,
        changed: &mut Vec<EntityId>,
    ) {
        let (attacker_id, attacker_player) = source;
        // A deserter is out of the fight: blasts and shots in flight pass it.
        if self.is_deserter(target) {
            return;
        }
        // A shot aimed at a third realm can still reach a truce partner
        // through a blast or pass-through. Even friendly fire must spare it.
        if self.diplomacy.peace.any()
            && let Some(owner) = self.combat_owner(target)
            && self.truce_until(attacker_player, owner).is_some()
        {
            return;
        }
        let mut power = power;
        let HitPower {
            attack,
            bonus,
            kind,
            ..
        } = power;
        let hit = HitRecord {
            attacker: attacker_id,
            tick: Tick(self.tick.0),
        };
        self.combat.stats.hits += 1;
        self.update_load(attacker_player, |row| row.hits += 1);
        // A hit is contact: a dozing rider that is hit wakes next tick.
        self.wake_formation_of(target);
        if let Some(&victim_index) = self.lookup.get(&target) {
            let victim = self.units[victim_index].state;
            let allied = self.spared(attacker_player, victim.player);
            if victim.hp == 0
                || (allied && power.area_hundredths.is_none())
                || self.embarked(target)
            {
                return;
            }
            let (melee, pierce) = self.unit_armour(target).unwrap_or_default();
            let raw = self
                .class_damage(
                    attacker_player,
                    target,
                    &power,
                    TargetClasses::Unit(victim.player, victim.kind),
                    melee,
                    pierce,
                )
                .unwrap_or_else(|| {
                    super::table::damage_components(attack, kind, melee, pierce, bonus)
                });
            let (victim_kind, victim_hp) = (victim.kind, victim.hp);
            let mut file_damage = 0;
            if self.ranks.count(target) > 0 {
                file_damage = self.strike_file(source, victim, &mut power, raw, hit, allied);
                if power.blows == 0 {
                    changed.push(target);
                    if !allied {
                        if self.lookup.contains_key(&attacker_id) {
                            self.combat.ally_attacks.push((
                                victim.player,
                                victim.position.tile_floor(),
                                attacker_id,
                            ));
                        }
                        self.retaliate(victim_index, attacker_id, changed);
                        if kind == DamageKind::Melee && power.area_hundredths.is_none() {
                            self.reflect_damage(
                                attacker_id,
                                (target, victim.player, victim_kind),
                                file_damage,
                                changed,
                            );
                        }
                    }
                    return;
                }
            }
            let quarters = |world: &Self, hp: u16| {
                u32::from(hp) * 4 + u32::from(world.combat.hp_quarters[target.0 as usize])
            };
            let before = quarters(self, victim_hp);
            let hp = self.apply_combat_damage(
                source,
                target,
                Some(victim.player),
                victim_hp,
                raw,
                &power,
            );
            let dealt = (before - quarters(self, hp)).saturating_add(file_damage);
            let victim = &mut self.units[victim_index].state;
            victim.hp = hp;
            if !allied {
                victim.last_hit = Some(hit);
            }
            let (victim_player, at) = (victim.player, victim.position.tile_floor());
            let lost = (hp == 0).then_some((victim.kind, victim.max_hp));
            if !allied {
                self.record_battle_impact(BattleImpact {
                    source,
                    victim: (target, victim_player),
                    at,
                    lost,
                });
            }
            self.combat.healing.notify(at);
            self.record_combat_hit(
                (!allied).then_some(attacker_player),
                victim_player,
                kind == super::DamageKind::Pierce,
                hp == 0,
            );
            let hostile = !allied && attacker_player != victim_player;
            if hostile && self.lookup.contains_key(&attacker_id) {
                self.combat
                    .ally_attacks
                    .push((victim_player, at, attacker_id));
            }
            if hp == 0 {
                let cause = if allied {
                    Death::UncreditedCombat
                } else {
                    Death::Weapon(attacker_id, attacker_player)
                };
                self.kill_unit_with_cause(victim_index, cause);
                if !power.held {
                    self.finish_target_attack(attacker_id, target, changed);
                }
            } else if hostile {
                self.retaliate(victim_index, attacker_id, changed);
            }
            changed.push(self.units[victim_index].state.id);
            if hp > 0 {
                self.note_wounded(victim_player, target);
            }
            if hostile && kind == super::DamageKind::Melee && power.area_hundredths.is_none() {
                self.reflect_damage(
                    attacker_id,
                    (target, victim_player, victim_kind),
                    dealt,
                    changed,
                );
            }
        } else if let Some(animal) = self.animal(target) {
            let before = animal.hp;
            let hp = self.apply_combat_damage(source, target, None, before, attack, &power);
            if self.strike_animal(target, attacker_id, before - hp) {
                self.finish_target_attack(attacker_id, target, changed);
            }
        } else if !self.hold_fire(attacker_player, target)
            && let Some(building) = self.building(target).filter(|b| {
                !b.is_unstarted()
                    && (power.area_hundredths.is_some() || !self.spared(attacker_player, b.player))
            })
        {
            let allied =
                power.area_hundredths.is_some() && self.spared(attacker_player, building.player);
            let raw = self.building_raw(attacker_player, target, &power);
            let first_damage = building.hp == building.max_hp;
            let hp = self.apply_combat_damage(
                source,
                target,
                Some(building.player),
                building.hp,
                raw,
                &power,
            );
            let hp = if power.held || power.blows > 1 {
                self.held_back(attacker_player, target, hp)
            } else {
                hp
            };
            self.wake_construction(target);
            let Some(building) = self.building_mut(target) else {
                return;
            };
            building.hp = hp;
            if !allied {
                building.last_hit = Some(hit);
            }
            let occupants: Vec<_> = building.garrison.iter().map(|g| g.unit.id).collect();
            let (building_kind, footprint) = (building.kind, building.footprint);
            let complete = building.is_complete();
            let seat = complete && building_kind.is_domain_seat();
            let (player, killed, max_hp) = (building.player, building.hp == 0, building.max_hp);
            if seat {
                self.watch_seat(target);
            }
            if first_damage && hp < max_hp {
                self.note_works_damage(target);
            }
            if !allied {
                self.record_battle_impact(BattleImpact {
                    source,
                    victim: (target, player),
                    at: super::tick::Goal::Building(footprint).centre().tile_floor(),
                    lost: None,
                });
            }
            self.record_combat_hit(
                (!allied).then_some(attacker_player),
                player,
                kind == super::DamageKind::Pierce,
                killed,
            );
            if killed {
                if complete
                    && building_kind == crate::BuildingKind::Wonder
                    && let Some((king, Some(home))) = self.king(player)
                    && home == target
                {
                    self.kill_holder(target, king, source, changed);
                }
                if !allied && player != attacker_player {
                    self.credit_raze_reward(attacker_player, player, building_kind, complete);
                    self.credit_combat_record(
                        source,
                        Credit::Raze,
                        self.building_visible_to(attacker_player, footprint),
                    );
                }
                // Ejection restores map units during this hit. Include their
                // identities in the ordinary delta for simulation consumers.
                changed.extend(occupants);
                if building_kind == crate::BuildingKind::Bridge {
                    let rect = footprint;
                    changed.extend(self.query_standing(rect).0.into_iter().map(|u| u.id));
                }
                if seat && !allied {
                    self.seat_razed(target, source, changed);
                }
                self.note_razed(target, attacker_id);
                self.destroy_building(target);
                if seat {
                    self.diplomacy.seats_razed += 1;
                    if building_kind == crate::BuildingKind::TownCenter {
                        self.alert_town_lost(target, player, footprint.min, false);
                    }
                }
                if !power.held {
                    self.finish_target_attack(attacker_id, target, changed);
                }
            }
        }
    }
}
