use super::*;
use crate::{GameUnit, UnitKind, UnitTask};

impl GameWorld {
    /// Passes living units on the map from `from` to `to`, with the soldiers
    /// who march with them, and returns how many people that is.
    pub(super) fn transfer_units(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        units: &[EntityId],
        changed: &mut Vec<EntityId>,
    ) -> u32 {
        let mut people = 0;
        // Deserters belong to nobody a winner could take them from.
        let units: Vec<_> = units
            .iter()
            .copied()
            .filter(|id| !self.economy.deserters.contains(id))
            .collect();
        let units = units.as_slice();
        let captain_hp = self.captain_hit_points(to);
        // Every soldier of the realm leaves its group. One at a time, each
        // departure would rewrite all the members still in it.
        self.leave_groups(units);
        for &id in units {
            let index = self.lookup[&id];
            let mut unit = self.units[index].state;
            let transport = self.economy.embarked.get(&id).copied();
            let relic = self.detach_conquered_relic(id);
            self.stop_unit_orders(index);
            self.cancel_garrison_order(id);
            self.cancel_trade(id);
            self.cancel_hunt(id);
            self.move_queues.remove(&id);
            if unit.kind == UnitKind::Steward {
                self.forget_steward(id);
            }
            if unit.kind == UnitKind::Abbot {
                self.forget_abbot(id);
            }
            if unit.kind == UnitKind::Spy {
                self.forget_spy(id);
            }
            if unit.kind == UnitKind::Ranger {
                self.forget_ranger(id);
            }
            let file = self.ranks.take(id);
            let extra = file.len() as u32;
            people += 1 + extra;
            for soldier in &file {
                self.forget_captain(soldier.id);
            }
            self.remove_unit(id);
            self.ranks.put(id, file);
            self.change_unit_census(from, Some(unit.kind), None, extra);
            self.change_unit_census(to, None, Some(unit.kind), extra);
            keep_health_share(&mut unit, captain_hp);
            reset_conquered_unit(&mut unit, to);
            if unit.kind == UnitKind::Spy {
                self.register_spy(id, to);
            }
            // The passenger must never briefly see the shore during transfer.
            if let Some(ship) = transport {
                self.economy.embarked.insert(id, ship);
            }
            self.insert_map_unit(unit, 0);
            self.attach_conquered_relic(id, relic);
            if let Some(transport) = transport {
                self.restore_embarked(id, transport);
            }
            self.change_unit_census(to, None, Some(unit.kind), 1);
            match unit.kind {
                UnitKind::Captain => self.register_captain(id),
                UnitKind::General => self.register_general(id),
                UnitKind::Steward => self.register_steward(id, to, unit.position),
                UnitKind::Abbot => self.register_abbot(id, to),
                UnitKind::Ranger => self.register_ranger(id, to),
                _ => {}
            }
            changed.push(id);
        }
        people
    }

    pub(super) fn transfer_conquered_assets(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        changed: &mut Vec<EntityId>,
    ) {
        let mut units: Vec<_> = self
            .units
            .matching(from, |unit| unit.hp > 0)
            .into_iter()
            .map(|at| self.units[at].state.id)
            .filter(|id| !self.economy.deserters.contains(id))
            .collect();
        let retained = self.inherit_field_army(from, to, &mut units, changed);
        self.transfer_units(from, to, &units, changed);

        self.transfer_conquered_buildings(from, to);
        let mut sheltered = Vec::new();
        let captain_hp = self.captain_hit_points(to);
        for (_, occupants) in self.economy.ejections.values_mut() {
            for occupant in occupants
                .iter_mut()
                .filter(|occupant| occupant.unit.player == from)
            {
                sheltered.push((occupant.unit.id, occupant.unit.kind));
                keep_health_share(&mut occupant.unit, captain_hp);
                reset_conquered_unit(&mut occupant.unit, to);
                occupant.intent = Default::default();
                occupant.steward = None;
                occupant.vassal = None;
            }
        }
        for (id, kind) in sheltered {
            self.forget_captain(id);
            self.combat
                .records
                .retire((id, from), false, self.statistics_tick());
            self.change_unit_census(from, Some(kind), None, 1);
            self.change_unit_census(to, None, Some(kind), 1);
        }
        self.transfer_conquered_herds(from, to);
        if retained {
            let _sight = self.part_span("inherit_sight");
            self.finish_army_sight(from, to);
        }
        let Some(loser) = self.economy.players.get_mut(&from) else {
            return;
        };
        let mut stockpile = std::mem::take(loser.debit_stock());
        let inhabitants = std::mem::take(&mut loser.population_used);
        let Some(winner) = self.economy.players.get_mut(&to) else {
            return;
        };
        winner.population_used = winner.population_used.saturating_add(inhabitants);
        for kind in [
            ResourceKind::Food,
            ResourceKind::Wood,
            ResourceKind::Gold,
            ResourceKind::Stone,
        ] {
            let balance = resource_amount(&mut winner.stockpile, kind);
            *balance = balance.saturating_add(*resource_amount(&mut stockpile, kind));
        }
        self.refresh_population_cap(from);
        self.refresh_population_cap(to);
    }
}

/// A won Captain fights with his new seat's figures and keeps the share of his
/// health. Other units keep their hit points.
pub(crate) fn keep_health_share(unit: &mut GameUnit, captain_hp: u16) {
    if !unit.kind.army_leader() || unit.hp == 0 || unit.max_hp == 0 {
        return;
    }
    let share = u32::from(unit.hp) * u32::from(captain_hp) / u32::from(unit.max_hp);
    unit.hp = share.max(1) as u16;
    unit.max_hp = captain_hp;
}

pub(crate) fn reset_conquered_unit(unit: &mut GameUnit, to: PlayerId) {
    unit.player = to;
    unit.previous_position = unit.position;
    unit.moving = false;
    unit.planning = false;
    unit.auto_scout = false;
    unit.sergeant = false;
    unit.stance_ordered = false;
    unit.attack_target = None;
    unit.last_hit = None;
    unit.task = if unit.carried.is_some() {
        UnitTask::Carrying
    } else {
        UnitTask::Idle
    };
}
