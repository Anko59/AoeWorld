//! Who of two sides that meet can fight now. The others march on: the rear of
//! a deep army joins once it has come near, and whoever has to walk round a
//! wall walks round it.
use crate::GameWorld;
use crate::game_world::parallel::par_map_into;
use aoe_core::{EntityId, WorldPosition};
use std::collections::BTreeSet;

/// What one of them does in the clash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// It strikes this enemy: already, or by the order it is given now.
    Fights { target: EntityId, ordered: bool },
    /// It takes blows and deals none now: a building, a villager, an idle
    /// ram, a fighter of a battle whose enemy has just fallen.
    Stands,
    /// It cannot come to an enemy from where it is.
    MarchesOn,
}

/// Those who fight now.
pub(super) struct Muster {
    pub(super) side: Vec<EntityId>,
    pub(super) other: Vec<EntityId>,
    /// Who takes the order to strike whom, and where it stands.
    pub(super) orders: Vec<(EntityId, EntityId, WorldPosition)>,
}

impl GameWorld {
    /// Read on the workers. Nobody is sent against a man who marches on: a bow
    /// can shoot over a wall while its victim still has to walk around it, and
    /// folding that victim in would stop the detour again every tick.
    pub(super) fn muster(&self, side: &[EntityId], other: &[EntityId]) -> Option<Muster> {
        // For a duel there is nobody else to turn to. If either fighter
        // marches on the whole clash fails. Test the defender first: the
        // attacker has usually just passed its own contact check.
        if let ([a], [b]) = (side, other) {
            let defender = self.part_in_clash(*b, side);
            if defender == Part::MarchesOn {
                return None;
            }
            let attacker = self.part_in_clash(*a, other);
            if attacker == Part::MarchesOn {
                return None;
            }
            return self.muster_present(side, other, &[attacker], &[defender]);
        }
        let parts = |men: &[EntityId], enemies: &[EntityId]| {
            let mut parts = Vec::new();
            par_map_into(men.len(), &mut parts, |k| {
                self.part_in_clash(men[k], enemies)
            });
            parts
        };
        let (mut ours, mut theirs) = (parts(side, other), parts(other, side));
        // Every turn but the last sends at least one more man on his way.
        loop {
            let away: BTreeSet<EntityId> = (side.iter().zip(&ours))
                .chain(other.iter().zip(&theirs))
                .filter_map(|(&id, part)| (*part == Part::MarchesOn).then_some(id))
                .collect();
            if away.is_empty() {
                break;
            }
            let near = |men: &[EntityId]| -> Vec<EntityId> {
                let near = men.iter().filter(|&id| !away.contains(id));
                near.copied().collect()
            };
            let ours_turned = self.strike_others(side, &mut ours, &away, &near(other));
            let theirs_turned = self.strike_others(other, &mut theirs, &away, &near(side));
            if !ours_turned && !theirs_turned {
                break;
            }
        }
        self.muster_present(side, other, &ours, &theirs)
    }

    fn muster_present(
        &self,
        side: &[EntityId],
        other: &[EntityId],
        ours: &[Part],
        theirs: &[Part],
    ) -> Option<Muster> {
        let mut orders = Vec::new();
        for (&id, part) in (side.iter().zip(ours)).chain(other.iter().zip(theirs)) {
            if let Part::Fights {
                target,
                ordered: true,
            } = *part
                && let Some(unit) = self.unit(id)
            {
                orders.push((id, target, unit.position));
            }
        }
        let stay = |men: &[EntityId], parts: &[Part]| -> Vec<EntityId> {
            let men = men.iter().zip(parts);
            men.filter_map(|(&id, part)| (*part != Part::MarchesOn).then_some(id))
                .collect()
        };
        let side = stay(side, ours);
        let other = stay(other, theirs);
        (!side.is_empty() && !other.is_empty()).then_some(Muster {
            side,
            other,
            orders,
        })
    }

    fn part_in_clash(&self, id: EntityId, enemies: &[EntityId]) -> Part {
        let Some(unit) = self.unit(id) else {
            return Part::Stands;
        };
        let own = self.combat.attackers.get(&id).map(|a| a.target);
        let Some(target) = own.or_else(|| self.clash_target(&unit, enemies)) else {
            return Part::Stands;
        };
        if self.held_goal(&unit, target).is_some() {
            return Part::Fights {
                target,
                ordered: own.is_none(),
            };
        }
        // The next round of its battle finds a fighter its next enemy.
        if self.combat.held.holds(id) && self.spot(target).is_none() {
            return Part::Stands;
        }
        Part::MarchesOn
    }

    /// Those of `men` whose enemy is `away` turn to one who is `near`, or
    /// march on too. Whether there was any.
    fn strike_others(
        &self,
        men: &[EntityId],
        parts: &mut [Part],
        away: &BTreeSet<EntityId>,
        near: &[EntityId],
    ) -> bool {
        let mut any = false;
        for (&id, part) in men.iter().zip(parts) {
            let Part::Fights { target, ordered } = *part else {
                continue;
            };
            if !away.contains(&target) {
                continue;
            }
            any = true;
            *part = match self.part_in_clash(id, near) {
                next @ Part::Fights { .. } if ordered => next,
                _ => Part::MarchesOn,
            };
        }
        any
    }
}
