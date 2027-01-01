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
        let mind = self.captain_mind(player);
        for (building, kind) in buildings {
            if self.economy.captains.recruits.contains_key(&building) {
                continue;
            }
            // Copied, because issue_train needs the world mutably. The seat
            // queue itself is immutable throughout play.
            let units = self
                .training_queue(player, kind)
                .iter()
                .filter_map(|&unit| {
                    let role = self.soldier_role(player, unit)?;
                    (weights[role] > 0 && self.upgrade_unit_kind(player, unit, researched) == unit)
                        .then_some((unit, role))
                })
                .collect();
            let view = mind::RecruitView {
                civilisation: self.civilisation_id(player),
                building: kind,
                units,
                // The one Engineer has a separate place even with all ten
                // companies full. Recheck after each workshop's purchase.
                engineer: kind == crate::BuildingKind::SiegeWorkshop && needs_engineer,
                counts,
                mix: weights,
                ram,
                stockpile: self
                    .player_economy(player)
                    .map(|p| p.stockpile)
                    .unwrap_or_default(),
            };
            for unit in mind::recruit(&mind, &view) {
                let role = view.units.iter().find(|&&(u, _)| u == unit).map(|u| u.1);
                let offered = role.is_some() || (view.engineer && unit == UnitKind::Engineer);
                if offered && self.buy_recruit(id, player, building, unit, work) {
                    if let Some(role) = role {
                        counts[role] += 1;
                    }
                    break;
                }
            }
        }
    }

    // Occupants can move before completion. A disconnected producer
    // would instead block every later order behind the paid recruit.
    fn recruit_can_join(
        &self,
        id: EntityId,
        player: PlayerId,
        building: EntityId,
        kind: UnitKind,
    ) -> bool {
        let (Some(captain), Some(site)) = (self.unit(id), self.building(building)) else {
            return false;
        };
        super::super::placement::perimeter_tiles(site.footprint).any(|exit| {
            !self.economy.blocked_tiles.contains(&exit)
                && self
                    .unit_tile_passable(kind, exit, &|| false)
                    .unwrap_or(false)
                && self.army_can_walk(player, kind, exit, captain.position.tile_floor())
        })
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
            || (self.vision.human_seats.contains(&player)
                && !self.recruit_can_join(id, player, building, kind))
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

    /// Resolve a paid recruit's commander once at completion, for both
    /// exit selection and company membership. A sheltered Captain has no
    /// map record, so use the Castle he entered during training.
    pub(in crate::game_world::economy) fn recruiting_captain_at(
        &self,
        building: EntityId,
        player: PlayerId,
    ) -> Option<(aoe_core::TileCoord, Option<aoe_core::TileRect>)> {
        let &id = self.economy.captains.recruits.get(&building)?;
        let owns = |u: GameUnit| {
            u.id == id && u.player == player && u.kind == UnitKind::Captain && u.hp > 0
        };
        if let Some(leader) = self.unit(id) {
            return owns(leader).then(|| (leader.position.tile_floor(), None));
        }
        self.player_buildings_of(player, crate::BuildingKind::Castle)
            .find(|b| b.garrison.iter().any(|held| owns(held.unit)))
            .map(|b| (b.footprint.min, Some(b.footprint)))
    }

    pub(crate) fn finish_captain_recruit(
        &mut self,
        building: EntityId,
        unit: EntityId,
        owned: bool,
    ) {
        if let Some(g) = self.cancel_captain_recruit(building)
            && owned
            && let Some(u) = self.unit(unit)
        {
            self.claim_captain_unit(g, u);
        }
    }
}
