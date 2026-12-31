//! Player orders take precedence over a Captain’s decisions.
use super::*;
use crate::EconomyError;
use aoe_core::Formation;

impl GameWorld {
    /// Preserve selection order and duplicates for the underlying command’s validation.
    pub fn captain_selection(&self, ids: &[EntityId]) -> Vec<EntityId> {
        let leaders: BTreeSet<_> = ids
            .iter()
            .copied()
            .filter(|id| {
                self.economy.captains.armies.contains_key(id)
                    || self.economy.generals.commands.contains_key(id)
            })
            .collect();
        ids.iter()
            .copied()
            .filter(|&id| {
                let captain = self.captain_of(id);
                let officer = captain.unwrap_or(id);
                captain.is_none_or(|g| !leaders.contains(&g))
                    && self.general_of(officer).is_none_or(|g| {
                        !leaders.contains(&g) || self.captain_under_player(g, officer)
                    })
            })
            .collect()
    }

    /// The player temporarily owns the soldier’s orders, including any queued legs.
    pub fn captain_player_order(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        destination: Option<WorldPosition>,
    ) {
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        let mut captains = Vec::new();
        for &id in &sorted {
            if self.unit(id).is_none_or(|u| u.player != player) {
                continue;
            }
            if self.economy.captains.armies.contains_key(&id) {
                self.captain_takes_player_order(id);
                captains.push(id);
            } else if let Some(commander) = self.captain_of(id) {
                if sorted.binary_search(&commander).is_ok() {
                    continue;
                }
                self.economy.captains.manual.insert(id, self.tick.0);
                self.economy.captains.controlled.mark([id]);
            } else if self
                .unit(id)
                .is_some_and(|u| u.hp > 0 && self.company_arm(u.player, u.kind).is_some())
                && self.vassal_controller(id).is_none()
            {
                // Never in an army: it is detached all the same, so a Captain
                // created or arriving later cannot census it. One small entry
                // per living ordered soldier, cleared on death.
                self.economy.captains.manual.insert(id, self.tick.0);
            }
        }
        for captain in captains {
            if self.economy.garrison_orders.contains_key(&captain) || self.embarked(captain) {
                self.hold_captain_army(captain);
            } else if let Some(destination) = destination {
                self.captain_march(captain, destination);
            }
        }
    }

    /// Resolve a mixed player selection into independent units and army
    /// commands. The roster owns its queued army waypoints.
    pub fn issue_player_formation_move(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
    ) -> Result<(), EconomyError> {
        self.issue_prepared_formation_move(
            player,
            ids,
            form,
            destination,
            queued,
            attack_move,
            None,
        )
    }

    /// `issue_player_formation_move` after a worker decided the read-only half.
    #[allow(clippy::too_many_arguments)]
    pub fn issue_prepared_formation_move(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
        prepared: Option<crate::PreparedFormationMove>,
    ) -> Result<(), EconomyError> {
        let plain = !ids.iter().any(|id| {
            self.economy.captains.armies.contains_key(id)
                || self.economy.generals.commands.contains_key(id)
        });
        if plain {
            self.issue_formation_move_prepared(
                player,
                ids,
                form,
                destination,
                queued,
                attack_move,
                prepared,
            )?;
            self.captain_player_order(player, ids, None);
            return Ok(());
        }
        let (ids, _) = self.formation_members(player, ids)?;
        let ids = self.captain_selection(&ids);
        let mut independent = Vec::new();
        let mut commanders = Vec::new();
        for &id in &ids {
            if self.economy.captains.armies.contains_key(&id)
                || self.economy.generals.commands.contains_key(&id)
            {
                commanders.push(id);
            } else if self
                .captain_of(id)
                .is_none_or(|g| ids.binary_search(&g).is_err())
            {
                independent.push(id);
            }
        }
        let mut accepted = false;
        let mut error = EconomyError::UnknownEntity;
        for id in commanders {
            if self.economy.generals.commands.contains_key(&id) {
                match self.order_general(
                    player,
                    id,
                    aoe_core::GeneralOrder::Move(destination),
                    queued,
                ) {
                    Ok(()) => accepted = true,
                    Err(reason) => error = reason,
                }
                continue;
            }
            match self.issue_owner_captain_move(id, destination, queued) {
                Ok(()) => {
                    self.captain_takes_player_order(id);
                    self.engineers_follow_order(player, id, &independent);
                    self.enlist_engineers(id);
                    independent.retain(|&member| self.captain_of(member) != Some(id));
                    accepted = true;
                }
                Err(reason) => error = reason,
            }
        }
        if !independent.is_empty() {
            match self.issue_formation_move(
                player,
                &independent,
                form,
                destination,
                queued,
                attack_move,
            ) {
                Ok(()) => {
                    self.captain_player_order(player, &independent, None);
                    accepted = true;
                }
                Err(reason) => error = reason,
            }
        }
        accepted.then_some(()).ok_or(error)
    }

    /// A target identifies the place to clear. Independent units still focus it.
    pub fn issue_player_attack(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        target: EntityId,
    ) -> Result<(), EconomyError> {
        let ids = self.captain_selection(&Self::canonical_group_selection(ids)?);
        if ids.iter().any(|&id| {
            self.unit(id)
                .map(|u| u.player)
                .or_else(|| self.building(id).map(|b| b.player))
                .is_some_and(|owner| owner != player)
        }) {
            return Err(EconomyError::NotOwner);
        }
        let mut accepted = false;
        let mut error = EconomyError::UnknownEntity;
        for &id in &ids {
            if self
                .captain_of(id)
                .is_some_and(|g| ids.binary_search(&g).is_ok())
            {
                continue;
            }
            if self.economy.captains.armies.contains_key(&id)
                || self.economy.generals.commands.contains_key(&id)
            {
                let goal = self
                    .attack_order_goal(target, player, true)
                    .map(|g| g.centre());
                match goal.ok_or(EconomyError::InvalidTarget).and_then(|at| {
                    self.issue_player_formation_move(
                        player,
                        &[id],
                        Formation::Line,
                        at,
                        false,
                        true,
                    )
                }) {
                    Ok(()) => accepted = true,
                    Err(reason) => error = reason,
                }
                continue;
            }
            // One unit is answered at once, an unreachable target refused;
            // a larger order searches in the combat phase, side by side.
            let issued = if ids.len() == 1 {
                self.issue_attack(player, id, target)
            } else {
                self.issue_attack_in_combat_phase(player, id, target)
            };
            match issued {
                Ok(()) => {
                    self.cancel_patrol(id);
                    self.discard_move_queue_for_order(id);
                    if let Some(attack) = self.combat.attackers.get_mut(&id) {
                        attack.resume = None;
                    }
                    self.captain_player_order(player, &[id], None);
                    accepted = true;
                }
                Err(reason) => error = reason,
            }
        }
        accepted.then_some(()).ok_or(error)
    }

    pub fn issue_captain_pacify(
        &mut self,
        player: PlayerId,
        id: EntityId,
        destination: WorldPosition,
    ) -> Result<(), EconomyError> {
        self.owned_captain(player, id)?;
        self.issue_player_formation_move(player, &[id], Formation::Line, destination, false, true)
    }

    /// Reposition an office holder during muster or a Vassal’s recall.
    pub(crate) fn issue_captain_move(
        &mut self,
        player: PlayerId,
        id: EntityId,
        destination: WorldPosition,
    ) -> Result<(), EconomyError> {
        let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if unit.kind != UnitKind::Captain || !self.economy.captains.armies.contains_key(&id) {
            return Err(EconomyError::WrongUnitKind);
        }
        self.issue_formation_move(
            player,
            &[id],
            aoe_core::Formation::Line,
            destination,
            false,
            true,
        )?;
        self.hold_captain_army(id);
        Ok(())
    }

    fn owned_captain(&self, player: PlayerId, id: EntityId) -> Result<(), EconomyError> {
        let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if unit.kind != UnitKind::Captain || !self.economy.captains.armies.contains_key(&id) {
            return Err(EconomyError::WrongUnitKind);
        }
        Ok(())
    }

    /// The Train button: a Captain buys recruits only while it is active, and
    /// it switches itself off once the army is full.
    pub fn issue_captain_training(
        &mut self,
        player: PlayerId,
        id: EntityId,
        enabled: bool,
    ) -> Result<(), EconomyError> {
        self.owned_captain(player, id)?;
        if let Some(a) = self.economy.captains.armies.get_mut(&id) {
            a.training = enabled;
        }
        self.set_army_recruitment(id);
        Ok(())
    }

    /// The unit-mix sliders, 0..=100 per role.
    pub fn issue_captain_mix(
        &mut self,
        player: PlayerId,
        id: EntityId,
        mix: [u8; 5],
    ) -> Result<(), EconomyError> {
        self.owned_captain(player, id)?;
        if mix.iter().any(|&share| share > 100) {
            return Err(EconomyError::InvalidTarget);
        }
        if let Some(a) = self.economy.captains.armies.get_mut(&id) {
            a.mix = mix;
        }
        self.set_army_recruitment(id);
        Ok(())
    }

    pub(super) fn hold_captain_army(&mut self, id: EntityId) {
        self.set_army_intent(id, Some(crate::ArmyGoal::Hold));
        self.reset_captain_army(id);
    }

    fn reset_captain_army(&mut self, id: EntityId) {
        self.cancel_captain_recall(id);
        let Some(a) = self.economy.captains.armies.get_mut(&id) else {
            return;
        };
        a.destination = None;
        a.owner_march = None;
        a.waypoints.clear();
        a.crossing = None;
        a.routed = None;
        a.layout = None;
        a.commander_march = None;
        a.follow = None;
        a.forget_standing_orders();
        for company in &mut a.companies {
            company.march = None;
            company.final_leg = false;
        }
        a.solo = true;
        a.state = CaptainState::Idle;
        let members: Vec<_> = a.members.iter().copied().collect();
        let bridge = a.bridge;
        self.stop_army_members(members.into_iter(), bridge);
    }
}
