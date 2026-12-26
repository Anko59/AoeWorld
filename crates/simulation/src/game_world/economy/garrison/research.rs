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
        if let Some((from, to)) = pair {
            self.upgrade_sheltered_line(player, from, to);
        }
        if let TechEffect::VillagerBonus { hp, .. } = effect {
            self.refresh_sheltered_units(player, |u| {
                if u.kind == UnitKind::Villager {
                    u.hp = u.hp.saturating_add(hp);
                    u.max_hp = u.max_hp.saturating_add(hp);
                }
            });
        }
    }

    pub(crate) fn upgrade_sheltered_line(
        &mut self,
        player: PlayerId,
        from: UnitKind,
        to: UnitKind,
    ) {
        if self
            .civilisation_rules(player)
            .is_some_and(|rules| !rules.unit_available(to))
        {
            return;
        }
        let hp = self
            .base_unit_stats(player, to)
            .hp
            .saturating_sub(self.base_unit_stats(player, from).hp);
        let native_hp =
            (from.is_imported() || to.is_imported()).then(|| self.unit_max_hit_points(player, to));
        let mut upgraded = 0;
        self.refresh_sheltered_units(player, |u| {
            if u.kind == from {
                u.kind = to;
                if let Some(maximum) = native_hp {
                    crate::civilisation::set_unit_max_hp(u, maximum);
                } else {
                    u.hp = u.hp.saturating_add(hp);
                    u.max_hp = u.max_hp.saturating_add(hp);
                }
                upgraded += 1;
            }
        });
        self.change_unit_census(player, Some(from), Some(to), upgraded);
    }

    pub(crate) fn refresh_sheltered_units(
        &mut self,
        player: PlayerId,
        mut update: impl FnMut(&mut crate::GameUnit),
    ) {
        let sheltering = self
            .economy
            .buildings
            .values()
            .filter(|b| b.garrison.iter().any(|g| g.unit.player == player))
            .map(|b| b.id)
            .collect::<Vec<_>>();
        // Detach only the shelters with affected occupants. The order is
        // still building id, then garrison slot, then pending ejections.
        for id in sheltering {
            let Some(b) = self.economy.buildings.get_mut(&id) else {
                continue;
            };
            self.vision.dirty_buildings.insert(id);
            for g in b.garrison.iter_mut().filter(|g| g.unit.player == player) {
                update(&mut g.unit);
            }
        }
        let units = self
            .economy
            .ejections
            .values_mut()
            .flat_map(|(_, units)| units);
        for g in units.filter(|g| g.unit.player == player) {
            update(&mut g.unit);
        }
    }
}
