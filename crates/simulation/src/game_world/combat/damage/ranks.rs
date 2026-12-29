//! An order is aimed at the file. Pair opposing soldiers at the instant
//! of impact. The file shares elevation and armour, but not health. A
//! penetrating hit never transfers its overkill to another body.
use super::{BattleImpact, DamageKind, Death, HitPower, HitRecord};
use crate::{GameUnit, GameWorld};
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// Approach and reload are shared. The file's front protects its leader.
    /// A large volley can reach the commander behind it.
    pub(super) fn strike_file(
        &mut self,
        source: (EntityId, PlayerId),
        head: GameUnit,
        power: &mut HitPower,
        raw: u16,
        hit: HitRecord,
        allied: bool,
    ) -> u32 {
        let n = self.ranks.count(head.id);
        let blows = u32::from(power.blows);
        let mut per_hit = *power;
        per_hit.blows = 1;
        let quarter = self.blow_quarters(source.0, head.id, raw, &per_hit);
        let mut dealt = 0u32;
        let at = head.position.tile_floor();
        let start = (source.0.0.wrapping_add(self.tick.0 as u32)) % n;
        // Visit decreasing slots so a swap-remove never hides a due blow.
        // Each soldier in the file takes a turn before the next cycle.
        let rows = blows / (n + 1);
        let rest = blows % (n + 1);
        let mut lost = 0;
        for i in (0..n).rev() {
            let hits = rows + u32::from((i + n - start) % n < rest);
            if hits == 0 {
                continue;
            }
            let soldier = self.ranks.get(head.id)[i as usize];
            let u = soldier.project(head);
            let before = u32::from(u.hp) * 4 + u32::from(self.combat.hp_quarters[u.id.0 as usize]);
            let damage = quarter
                .saturating_mul(u64::from(hits))
                .min(u64::from(before)) as u32;
            let left = before - damage;
            let hp = (left / 4) as u16;
            let dead = hp == 0;
            self.combat.hp_quarters[u.id.0 as usize] = if dead { 0 } else { (left % 4) as u8 };
            self.ranks
                .wound(head.id, i as usize, u.max_hp.saturating_sub(hp), dead);
            let damage = if dead { before } else { damage };
            dealt = dealt.saturating_add(damage);
            self.observe_damage(source.0, u.id, damage);
            self.tally_damage(source.0, u.id, damage);
            self.record_combat_hit(
                (!allied).then_some(source.1),
                u.player,
                power.kind == DamageKind::Pierce,
                dead,
            );
            if dead {
                lost += 1;
                // Folding removed the body from the map, but the soldier
                // still held a place in its Captain's army and company.
                self.forget_captain(u.id);
                self.record_unit_outcome(
                    u.id,
                    u.player,
                    u.kind,
                    if allied {
                        Death::UncreditedCombat
                    } else {
                        Death::Weapon(source.0, source.1)
                    },
                );
                self.credit_death_refund(u);
                self.combat
                    .records
                    .retire((u.id, u.player), true, self.statistics_tick());
                if !allied {
                    self.record_battle_impact(BattleImpact {
                        source,
                        victim: (u.id, u.player),
                        at,
                        lost: Some((u.kind, u.max_hp)),
                    });
                }
            }
        }
        self.combat.healing.notify(at);
        if self.ranks.injured(head.id) {
            self.note_wounded(head.player, head.id);
        }
        if lost > 0 {
            self.change_unit_census(head.player, Some(head.kind), None, lost);
            if let Some(p) = self.economy.players.get_mut(&head.player) {
                p.population_used = p.population_used.saturating_sub(lost);
            }
            self.wake_player_training(head.player);
        }
        if !allied {
            let index = self.lookup[&head.id];
            self.units[index].state.last_hit = Some(hit);
            self.diplomacy
                .record_hostile_damage(source.1, head.player, self.tick.0);
            if lost == 0 {
                self.record_battle_impact(BattleImpact {
                    source,
                    victim: (head.id, head.player),
                    at,
                    lost: None,
                });
            }
        }
        power.blows = rows as u16;
        dealt
    }
}
