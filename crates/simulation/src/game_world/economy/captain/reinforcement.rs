use super::*;
impl GameWorld {
    pub(super) fn reinforcement_counts(
        &self,
        id: EntityId,
        player: PlayerId,
        army: &Army,
    ) -> [usize; 5] {
        let mut counts = self.captain_counts(id, army).map(usize::from);
        for &kind in army.pending.values() {
            if let Some(r) = self.soldier_role(player, kind) {
                counts[r] += 1;
            }
        }
        counts
    }

    pub(super) fn captain_reinforce(
        &mut self,
        id: EntityId,
        player: PlayerId,
        work: &mut CaptainWork,
    ) {
        let Some(a) = self.economy.captains.armies.get(&id) else {
            return;
        };
        // Nothing is bought until the player presses Train.
        if !a.training {
            return;
        }
        let weights = a.mix;
        let mut counts = self.reinforcement_counts(id, player, a);
        use aoe_core::UnitClass::*;
        let needs_engineer = a.engineer_vacancy()
            && self
                .economy
                .dropoffs
                .get(&(player, crate::BuildingKind::SiegeWorkshop))
                .is_some_and(|ids| !ids.is_empty())
            && self
                .training_queue(player, crate::BuildingKind::SiegeWorkshop)
                .contains(&UnitKind::Engineer);
        if !needs_engineer
            && ![Infantry, Ranged, Cavalry, Siege, Scout]
                .into_iter()
                .any(|class| {
                    class.soldier_role().is_some_and(|r| {
                        weights[r] > 0 && self.army_has_class_room(a, player, class)
                    })
                })
        {
            // Full: stay idle until the player presses Train again.
            if let Some(a) = self.economy.captains.armies.get_mut(&id) {
                a.training = false;
            }
            self.set_army_recruitment(id);
            return;
        }
        // The sliders' ratios; a role at zero is never bought. Cross
        // multiplication avoids floats.
        let mut roles: Vec<usize> = (0..5).filter(|&r| weights[r] > 0).collect();
        let Some(centre) = self.unit(id).map(|u| u.position) else {
            return;
        };
        let Some(army) = self.economy.captains.armies.get_mut(&id) else {
            return;
        };
        let mut cursors = std::mem::take(&mut army.production_scan);
        cursors.resize(self.military_sites(player).len(), 0);
        let mut buildings = Vec::new();
        // Rotate bounded slices of each index. Out-of-sphere buildings must
        // not keep a later, eligible building hidden forever.
        for (slot, &kind) in self.military_sites(player).iter().enumerate() {
            let Some(ids) = self
                .economy
                .dropoffs
                .get(&(player, kind))
                .filter(|ids| !ids.is_empty())
            else {
                cursors[slot] = 0;
                continue;
            };
            let start = cursors[slot] % ids.len();
            let count = ids.len().min(25);
            for &building in ids[start..].iter().chain(&ids[..start]).take(count) {
                work.building_visits += 1;
                if let Some(b) = self.building(building)
                    && b.is_complete()
                    && b.hp > 0
                    && b.production_queue.is_empty()
                    && super::super::placement::position(b.footprint.min)
                        .is_ok_and(|p| in_influence(centre, p))
                {
                    buildings.push((b.id, b.kind));
                }
            }
            cursors[slot] = (start + count) % ids.len();
        }
        if let Some(a) = self.economy.captains.armies.get_mut(&id) {
            a.production_scan = cursors;
        }
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        // The preferred workshop line is the same at every producer.
        let ram = self.upgrade_unit_kind(player, UnitKind::BatteringRam, researched);
        for (building, kind) in buildings {
            if self.economy.captains.recruits.contains_key(&building) {
                continue;
            }
            // The one Engineer has a separate place even with all ten
            // companies full. Recheck after each workshop's purchase.
            if kind == crate::BuildingKind::SiegeWorkshop
                && needs_engineer
                && self.buy_recruit(id, player, building, UnitKind::Engineer, work)
            {
                continue;
            }
            roles.sort_by(|&a, &b| {
                ((counts[a] + 1) * usize::from(weights[b]))
                    .cmp(&((counts[b] + 1) * usize::from(weights[a])))
                    .then(a.cmp(&b))
            });
            // Retain only indices across issue_train, which needs the world
            // mutably. The seat queue itself is immutable throughout play.
            let roster = self.training_queue(player, kind);
            let preferred = roster.iter().position(|&unit| unit == ram);
            let order = preferred
                .into_iter()
                .chain((0..roster.len()).filter(|&i| Some(i) != preferred));
            'roles: for &r in &roles {
                for index in order.clone() {
                    let unit = self.training_queue(player, kind)[index];
                    if self.soldier_role(player, unit) == Some(r)
                        && self.upgrade_unit_kind(player, unit, researched) == unit
                        && self.buy_recruit(id, player, building, unit, work)
                    {
                        counts[r] += 1;
                        break 'roles;
                    }
                }
            }
        }
    }

    fn buy_recruit(
        &mut self,
        id: EntityId,
        player: PlayerId,
        building: EntityId,
        kind: UnitKind,
        work: &mut CaptainWork,
    ) -> bool {
        if !self.army_has_room(&self.economy.captains.armies[&id], player, kind)
            || self.issue_train(player, building, kind).is_err()
        {
            return false;
        }
        let Some(actual) = self
            .building(building)
            .and_then(|b| b.production_queue.back()?.kind.unit())
        else {
            return false;
        };
        let Some(army) = self.economy.captains.armies.get_mut(&id) else {
            return false;
        };
        army.pending.insert(building, actual);
        self.economy.captains.recruits.insert(building, id);
        work.orders += 1;
        true
    }

    pub(crate) fn cancel_captain_recruit(&mut self, building: EntityId) -> Option<EntityId> {
        let recruit = self.economy.captains.recruits.remove(&building)?;
        if let Some(a) = self.economy.captains.armies.get_mut(&recruit) {
            a.pending.remove(&building);
        }
        Some(recruit)
    }
    pub(crate) fn finish_captain_recruit(&mut self, building: EntityId, unit: EntityId) {
        let Some(g) = self.cancel_captain_recruit(building) else {
            return;
        };
        let Some(u) = self.unit(unit) else { return };
        let owned = self.unit(g).map_or_else(
            || {
                // A sheltered commander has no map record. Only completion
                // needs this indexed Castle lookup; ordinary ticks do not.
                self.player_buildings_of(u.player, crate::BuildingKind::Castle)
                    .any(|b| {
                        b.garrison.iter().any(|held| {
                            held.unit.id == g
                                && held.unit.kind == UnitKind::Captain
                                && held.unit.player == u.player
                                && held.unit.hp > 0
                        })
                    })
            },
            |leader| leader.player == u.player && leader.kind == UnitKind::Captain && leader.hp > 0,
        );
        if owned {
            self.claim_captain_unit(g, u);
        }
    }
}
