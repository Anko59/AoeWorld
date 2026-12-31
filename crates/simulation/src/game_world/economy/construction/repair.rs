//! Repairing a completed building: integer HP work priced at half its cost.
use super::super::Stockpile;
use crate::GameWorld;
use aoe_core::EntityId;

impl GameWorld {
    /// Integer repair work, priced at half the building's original cost for
    /// a full HP bar. HP thresholds retain fractional resource costs without
    /// introducing a clock or an unbounded per-builder accumulator.
    pub(super) fn repair_building(&mut self, id: EntityId, builders: u64) {
        let Some(b) = self.economy.buildings.get(&id) else {
            return;
        };
        let hp = u64::from(b.hp);
        let max = u64::from(b.max_hp);
        let next = (hp + ((builders + 2) * max / b.work_total.max(1)).max(1)).min(max);
        let cost = b.construction_cost(self.building_cost(b.player, b.kind));
        let charge = |amount| {
            ((u64::from(amount) * next / (2 * max)) - (u64::from(amount) * hp / (2 * max))) as u32
        };
        let bill = Stockpile {
            food: charge(cost.food),
            wood: charge(cost.wood),
            gold: charge(cost.gold),
            stone: charge(cost.stone),
        };
        let managed = self.economy.builders.members.get(&id).is_some_and(|crew| {
            crew.iter().all(|worker| {
                self.economy
                    .builders
                    .get(worker)
                    .is_some_and(|t| t.works_repair)
            })
        });
        let personal = self
            .office(crate::OfficeId::master_builder(id))
            .is_some_and(|o| o.personal_works(o.works_order(self.tick.0)));
        let defend = self.office_danger_at(b.player, b.footprint.min);
        let Some(player) = self.economy.players.get_mut(&b.player) else {
            return;
        };
        if managed
            && !personal
            && !defend
            && player
                .check_reserve(bill, self.tick.0, u64::from(self.config.tick_hz))
                .is_err()
        {
            return;
        }
        let s = player.debit_stock();
        if s.food < bill.food || s.wood < bill.wood || s.gold < bill.gold || s.stone < bill.stone {
            return;
        }
        s.food -= bill.food;
        s.wood -= bill.wood;
        s.gold -= bill.gold;
        s.stone -= bill.stone;
        self.mark_building_changed(id);
        if let Some(building) = self.economy.buildings.get_mut(&id) {
            building.hp = next as u16;
        }
        if next == max {
            self.combat.hp_quarters[id.0 as usize] = 0;
            self.finish_works_repair(id);
        }
    }
}
