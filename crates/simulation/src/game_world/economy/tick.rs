use crate::{GameUnit, GameWorld, PreparedResourceDepletion};
use aoe_core::EntityId;

/// A phase of one authoritative tick, reported to `advance_with_probe`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TickPhase {
    Movement,
    Spacing,
    Wildlife,
    Combat,
    Construction,
    Gathering,
    ResearchTraining,
    StewardEconomy,
    BuildingMemory,
    Changed,
}

impl GameWorld {
    pub fn advance(&mut self) -> Vec<GameUnit> {
        self.advance_with_resource_sink(&mut |_| true)
    }

    /// The adapter accepts a validated resource transaction before simulation
    /// commits it. A refused transaction earns no carried resource.
    pub fn advance_with_resource_sink(
        &mut self,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> Vec<GameUnit> {
        self.advance_with_probe(sink, &mut |_| {})
    }

    /// Same tick as `advance_with_resource_sink`; `probe` is called as each
    /// phase finishes so a caller can attribute time without a clock here.
    pub fn advance_with_probe(
        &mut self,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        probe: &mut impl FnMut(TickPhase),
    ) -> Vec<GameUnit> {
        if self.relic_winner().is_some() {
            return Vec::new();
        }
        #[cfg(test)]
        {
            let units = &self.units;
            self.collisions
                .resync_bodies(|index| units[index].state.position);
        }
        self.economy.stewards.automatic = true;
        let changed = self.advance_phases(sink, probe);
        self.refresh_diffusion();
        self.advance_relic_victory();
        self.publish_unit_changes(&changed);
        self.recover_market_prices();
        if self
            .tick
            .0
            .is_multiple_of(60 * u64::from(self.config.tick_hz))
        {
            self.sample_waste();
        }
        self.economy.stewards.automatic = false;
        // Sweeps reject by the index's copy of each centre, not the unit's.
        #[cfg(test)]
        self.collisions
            .assert_bodies(|index| self.units[index].state.position);
        changed
    }

    fn advance_phases(
        &mut self,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
        probe: &mut impl FnMut(TickPhase),
    ) -> Vec<GameUnit> {
        // A consumer has one tick to drain these bounded changes. Keeping an
        // undrained history would grow storage without a transport obligation.
        self.economy.depletions.clear();
        self.ranks.soldier_ticks += self.ranks.alive as u64;
        // Before movement: an order given to a deserter never takes a step.
        let mut walked = Vec::new();
        self.advance_deserters(&mut walked);
        let mut changed = self.advance_movement();
        changed.append(&mut walked);
        self.with_order_issuer(crate::OrderIssuer::AutoScout, |w| {
            w.advance_auto_scout(&mut changed)
        });
        self.with_order_issuer(crate::OrderIssuer::Automation, |w| {
            w.advance_trade(&mut changed)
        });
        probe(TickPhase::Movement);
        {
            let _span = self.part_span("spacing_ships");
            self.advance_transports(&mut changed);
            self.advance_navy(&mut changed);
        }
        self.advance_spacing(&mut changed);
        {
            let _span = self.part_span("spacing_relics");
            self.advance_relics();
        }
        probe(TickPhase::Spacing);
        self.advance_wildlife(&mut changed);
        self.advance_wildlife_ranges();
        if self.economy.resource_recovery.ready(self.tick.0) {
            self.advance_resource_recovery(sink);
        }
        probe(TickPhase::Wildlife);
        self.charge_food_upkeep();
        self.charge_wood_upkeep();
        self.advance_deals();
        self.advance_truces();
        if self.economy.gatherers.is_empty()
            && !self.has_pending_conquest()
            && self.combat.is_idle()
            && self.economy.builders.is_empty()
            && self.economy.garrison_orders.is_empty()
            && self.economy.ejections.is_empty()
            && self.economy.buildings.is_empty()
            && self.wildlife.is_idle()
            && self.economy.captains.armies.is_empty()
            && self.economy.generals.commands.is_empty()
        {
            self.refill_route_budgets();
            if !changed.is_empty() {
                self.remember_visible_buildings();
            }
            return self.collect_changed(changed);
        }
        self.advance_garrisons(&mut changed);
        self.advance_combat(&mut changed);
        self.advance_sieges(&mut changed);
        self.advance_surrender(&mut changed);
        probe(TickPhase::Combat);
        self.advance_construction(&mut changed);
        self.advance_gates();
        probe(TickPhase::Construction);
        let gathered = changed.len();
        self.advance_gathering(sink, &mut changed);
        probe(TickPhase::Gathering);
        let training_next = self.advance_research(&mut changed);
        self.advance_training(&mut changed);
        self.advance_army_orders();
        for building in training_next {
            self.start_production_head(building);
        }
        probe(TickPhase::ResearchTraining);
        self.with_manager_funds(|w| w.advance_managers(&mut changed));
        probe(TickPhase::StewardEconomy);
        self.remember_visible_buildings();
        probe(TickPhase::BuildingMemory);
        self.refill_route_budgets();
        self.economy.late_changed = changed[gathered..].to_vec();
        let collected = self.collect_changed(changed);
        probe(TickPhase::Changed);
        collected
    }

    /// The offices' turn, each under a timer of its own (`STEWARD_SPANS`).
    fn advance_managers(&mut self, changed: &mut Vec<EntityId>) {
        use crate::OrderIssuer::{Captain, Steward, Vassal};
        let span = self.steward_span("captains_look");
        let army_turns = self.prepare_army_turns();
        drop(span);
        let span = self.steward_span("office_safety");
        self.with_order_issuer(Steward, |w| w.advance_office_safety());
        drop(span);
        let span = self.steward_span("vassals");
        self.with_order_issuer(Vassal, |w| w.advance_vassals(changed));
        drop(span);
        let span = self.steward_span("send_builders");
        self.dispatch_construction(changed);
        drop(span);
        // Repairs have run. Give farms and houses first claim before reinforcements.
        let span = self.steward_span("stewards");
        self.with_order_issuer(Steward, |w| w.advance_stewards(changed));
        drop(span);
        let span = self.steward_span("captains_act");
        self.with_order_issuer(Captain, |w| {
            w.apply_army_turns(changed, army_turns);
            w.advance_generals(changed);
        });
        drop(span);
        let _span = self.steward_span("other_offices");
        self.with_order_issuer(Steward, |w| w.advance_main_roads(changed));
        self.advance_province_stewards();
        self.advance_governors();
        self.advance_abbots();
        self.advance_rangers();
        self.advance_spies();
        self.flush_alerts();
    }

    /// Every phase reports only the ids it touched. Their dirty bits dedupe
    /// them and read back in id order, with no sort, and one final fetch
    /// returns each changed unit's end-of-tick state — the same output as
    /// when the phases pushed whole unit records. Economy may alter a mover a
    /// second time in the same tick; the fetch returns that final state, not
    /// the earlier movement interpolation state.
    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    fn collect_changed(&mut self, ids: Vec<EntityId>) -> Vec<GameUnit> {
        self.passes
            .record(crate::game_world::Pass::CollectChanged, ids.len());
        let mut dirty = std::mem::take(&mut self.movement_scratch.changed);
        for &id in &ids {
            dirty.insert(id);
        }
        let changed = dirty
            .iter()
            .filter_map(|id| {
                let u = self.unit(id)?;
                self.report_waiting_worker(&u);
                Some(u)
            })
            .collect();
        dirty.clear();
        self.movement_scratch.changed = dirty;
        changed
    }
}
