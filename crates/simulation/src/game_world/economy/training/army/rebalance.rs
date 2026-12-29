//! Only move a waiter if joining another queue beats its present position.
//! Keep stable entry IDs on ties, including when a player has queued behind us.
use super::*;

// Leave room and resources for personal orders. A reserved queue still
// competes on time, so further men can wait outside it without paying.
const DEPTH: usize = 5;

impl GameWorld {
    pub(super) fn reconsider_army(
        &mut self,
        order: &mut ArmyOrder,
        offers: &mut [Offers],
        trips: &mut Trips,
    ) -> bool {
        let mut no_way = false;
        let mut waiting = Vec::new();
        let mut last = None;
        for &(id, _) in order.entries.keys() {
            if last == Some(id) {
                continue;
            }
            last = Some(id);
            let Some(b) = self.building(id) else { continue };
            let mut end = 0;
            for (index, e) in b.production_queue.iter().enumerate() {
                end += e.total_ticks.saturating_sub(e.progress_ticks);
                let Some(&line) = order.entries.get(&(id, e.id)) else {
                    continue;
                };
                let walk = offers[usize::from(line)].walk(self, order, trips, id);
                if index == 0 || e.progress_ticks != 0 {
                    no_way |= walk.is_none();
                    continue;
                }
                let arrival = walk.map_or(u64::MAX, |walk| self.army_queue_time(&b, end) + walk);
                waiting.push((arrival, id, e.id, line, e.total_ticks, walk));
            }
        }
        waiting.sort_unstable();
        for (_, id, entry, line, duration, walk) in waiting.into_iter().rev() {
            let at = usize::from(line);
            let Some(b) = self.economy.buildings.get(&id) else {
                continue;
            };
            let Some(index) = b.production_queue.iter().position(|e| e.id == entry) else {
                continue;
            };
            // An earlier transfer may have shortened this wait, especially
            // when slow and fast walkers share a queue.
            let arrival = walk.map_or(u64::MAX, |walk| {
                let work = b
                    .production_queue
                    .iter()
                    .take(index + 1)
                    .map(|e| e.total_ticks.saturating_sub(e.progress_ticks))
                    .sum();
                self.army_queue_time(b, work) + walk
            });
            let next = offers[at].earlier_open(self, order, trips, arrival);
            if walk.is_some() && next.is_none() {
                continue;
            }
            let old = b.production_queue[index];
            let Some(balance) = self.economy.players.get(&order.player).copied() else {
                continue;
            };
            // While the order is detached, ordinary cancellation releases
            // the reservation and payment without shrinking demand.
            if self
                .issue_cancel_production(order.player, id, entry, false)
                .is_err()
            {
                continue;
            }
            if let Some(other) = next {
                let purchases = self.economy.warship_purchases;
                let moved = self.enqueue_army(order, offers, at, other);
                self.economy.warship_purchases = purchases;
                if moved.is_ok()
                    && let Some(state) = self.economy.players.get_mut(&order.player)
                {
                    state.transferred_payment(&balance);
                }
                if moved.is_err() && arrival != u64::MAX {
                    // A change in price, food or office eligibility can
                    // refuse the transfer. Restore the exact waiter in place.
                    self.economy.players.insert(order.player, balance);
                    if let Some(b) = self.economy.buildings.get_mut(&id) {
                        b.production_queue.insert(index, old);
                    }
                    self.reserve_production(order.player, old.kind);
                    continue;
                }
            } else {
                no_way |= offers[at].empty();
            }
            order.entries.remove(&(id, entry));
            order.lines[at].queued -= 1;
            for line in &mut *offers {
                line.changed(id, duration, 0);
            }
        }
        no_way
    }

    pub(super) fn army_queue_full(&self, order: &ArmyOrder, id: EntityId) -> bool {
        order.entries.range((id, 0)..=(id, u64::MAX)).count() >= DEPTH
            || self
                .economy
                .buildings
                .get(&id)
                .is_none_or(|b| b.production_queue.len() >= VILLAGE_RULES.production_queue_limit)
    }

    pub(super) fn enqueue_army(
        &mut self,
        order: &mut ArmyOrder,
        offers: &mut [Offers],
        at: usize,
        id: EntityId,
    ) -> Result<(), EconomyError> {
        let kind = UnitKind::from_code(order.lines[at].kind).ok_or(EconomyError::WrongUnitKind)?;
        self.issue_train(order.player, id, kind)?;
        let b = self
            .economy
            .buildings
            .get(&id)
            .ok_or(EconomyError::UnknownEntity)?;
        let entry = b
            .production_queue
            .back()
            .ok_or(EconomyError::UnknownEntity)?;
        order.entries.insert((id, entry.id), at as u8);
        order.lines[at].queued += 1;
        for line in offers {
            line.changed(id, 0, entry.total_ticks);
        }
        Ok(())
    }

    /// The next and last arrivals in the paid queues. An unplaced remainder
    /// has no honest finish time, since payment and housing can stall it.
    pub(super) fn army_estimate(
        &self,
        order: &ArmyOrder,
        offers: &mut [Offers],
        trips: &mut Trips,
    ) -> Option<[u64; 2]> {
        if order.entries.is_empty()
            || order.lines.iter().any(|line| line.left() > 0)
            || order.waits != ArmyWait::Nothing
        {
            return None;
        }
        let mut first = u64::MAX;
        let mut last = 0;
        let mut previous = None;
        for &(id, _) in order.entries.keys() {
            if previous == Some(id) {
                continue;
            }
            previous = Some(id);
            let b = self.building(id)?;
            let mut end = 0;
            for e in &b.production_queue {
                end += e.total_ticks.saturating_sub(e.progress_ticks);
                if let Some(&line) = order.entries.get(&(id, e.id)) {
                    let arrival = self.army_queue_time(&b, end)
                        + offers[usize::from(line)].walk(self, order, trips, id)?;
                    first = first.min(arrival);
                    last = last.max(arrival);
                }
            }
        }
        Some([first, last].map(|ticks| ticks.div_ceil(self.config.tick_hz.into())))
    }
}
