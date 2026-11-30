use crate::{GameWorld, Tech, TechEffect, UnitKind};
use aoe_core::PlayerId;

impl GameWorld {
    pub(crate) fn upgrade_garrisoned_units(&mut self, player: PlayerId, tech: Tech) {
        let effect = tech.rules().effect;
        let pair = match effect {
            TechEffect::UpgradeMilitia => Some((UnitKind::Militia, UnitKind::ManAtArms)),
            TechEffect::UpgradeUnit { from, to } => Some((from, to)),
            _ => None,
        };
        let upgrade = pair
            .filter(|&(_, to)| {
                self.civilisation_rules(player)
                    .is_none_or(|r| r.unit_available(to))
            })
            .map(|(from, to)| {
                let hp = self
                    .base_unit_stats(player, to)
                    .hp
                    .saturating_sub(self.base_unit_stats(player, from).hp);
                (from, to, hp)
            });
        let mut upgraded = 0;
        let sheltering = self
            .economy
            .buildings
            .values()
            .filter(|b| b.garrison.iter().any(|g| g.unit.player == player))
            .map(|b| b.id)
            .collect::<Vec<_>>();
        self.vision.dirty_buildings.extend(sheltering);
        let units = self
            .economy
            .buildings
            .values_mut()
            .flat_map(|b| &mut b.garrison)
            .chain(
                self.economy
                    .ejections
                    .values_mut()
                    .flat_map(|(_, units)| units),
            );
        for g in units.filter(|g| g.unit.player == player) {
            let u = &mut g.unit;
            if let TechEffect::VillagerBonus { hp, .. } = effect
                && u.kind == UnitKind::Villager
            {
                u.hp = u.hp.saturating_add(hp);
                u.max_hp = u.max_hp.saturating_add(hp);
            }
            if let Some((from, to, hp)) = upgrade
                && u.kind == from
            {
                u.kind = to;
                upgraded += 1;
                u.hp = u.hp.saturating_add(hp);
                u.max_hp = u.max_hp.saturating_add(hp);
            }
        }
        if let Some((from, to, _)) = upgrade {
            self.change_unit_census(player, Some(from), Some(to), upgraded);
        }
    }
}
