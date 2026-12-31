use super::*;

impl Command {
    pub(super) fn open_places(&self) -> usize {
        usize::from(self.wanted).saturating_sub(self.captains.len())
    }

    pub(in crate::game_world::economy) fn successor(&self, world: &GameWorld) -> Option<EntityId> {
        if self.open_places() == 0 {
            return None;
        }
        self.lost.iter().copied().find(|dead| {
            world
                .economy
                .captains
                .vacancies
                .get(dead)
                .is_some_and(|a| a.replacement.is_none())
        })
    }
}

impl GameWorld {
    /// An idle Castle reserves exactly one queue head. No broad queue scans and
    /// no change to the player's own cancellation or refund rules.
    pub(super) fn train_captains(&mut self, unit: GameUnit) {
        let c = &self.economy.generals.commands[&unit.id];
        let need = usize::from(c.wanted).saturating_sub(c.captains.len() + c.pending.len());
        if need == 0 {
            return;
        }
        let gather = c
            .order
            .and_then(GeneralOrder::destination)
            .unwrap_or(unit.position);
        let mut sites: Vec<_> = self
            .player_buildings_of(unit.player, BuildingKind::Castle)
            .filter(|b| b.is_complete() && b.hp > 0 && b.production_queue.is_empty())
            .map(|b| {
                let at =
                    super::super::placement::position(b.footprint.min).unwrap_or(unit.position);
                (super::super::captain::distance(gather, at), b.id)
            })
            .collect();
        sites.sort_unstable();
        for (_, site) in sites.into_iter().take(need) {
            if self
                .issue_train(unit.player, site, UnitKind::Captain)
                .is_err()
            {
                break;
            }
            let Some(entry) = self
                .building(site)
                .and_then(|b| b.production_queue.front().copied())
            else {
                continue;
            };
            let m = &mut self.economy.generals;
            if let Some(c) = m.commands.get_mut(&unit.id) {
                c.pending.insert(site, entry.id);
                m.castles.insert(site, unit.id);
            }
        }
    }

    pub(crate) fn cancel_general_recruit(&mut self, castle: EntityId) -> Option<(EntityId, u64)> {
        let m = &mut self.economy.generals;
        let general = m.castles.remove(&castle)?;
        let serial = m.commands.get_mut(&general)?.pending.remove(&castle)?;
        Some((general, serial))
    }

    pub(crate) fn finish_general_recruit(
        &mut self,
        player: PlayerId,
        castle: EntityId,
        serial: u64,
        captain: EntityId,
    ) -> bool {
        let Some((general, expected)) = self.cancel_general_recruit(castle) else {
            return false;
        };
        if serial != expected || self.economy.generals.commands[&general].open_places() == 0 {
            return false;
        }
        // The last arrival fills the final open place. Select his waiting
        // companies before changing that count.
        let dead = self.economy.generals.commands[&general].successor(self);
        self.attach_army(general, captain);
        if let Some(dead) = dead {
            self.send_successor(captain, dead);
            // Retain the claim until the successor reaches the company, even if he dies en route.
        }
        // Only newly commissioned Captains start with Train on. The player
        // may change either the mix or the switch at any time thereafter.
        let _ = self.issue_captain_training(player, captain, true);
        true
    }

    /// A hand-trained Captain can take an unpaid vacancy even when the
    /// manager reserve is closed. Never displace a paid successor.
    pub(in crate::game_world::economy) fn unpaid_command(
        &self,
        dead: EntityId,
    ) -> Option<EntityId> {
        let g = *self.economy.generals.fallen.get(&dead)?;
        let c = self.economy.generals.commands.get(&g)?;
        (c.open_places() > c.pending.len()).then_some(g)
    }

    pub(in crate::game_world::economy) fn assign_manual_successor(
        &mut self,
        dead: EntityId,
        captain: EntityId,
    ) {
        if let Some(g) = self.unpaid_command(dead) {
            self.attach_army(g, captain);
        }
    }

    pub(crate) fn close_general_vacancy(&mut self, dead: EntityId) {
        let m = &mut self.economy.generals;
        if let Some(id) = m.fallen.remove(&dead)
            && let Some(c) = m.commands.get_mut(&id)
        {
            c.lost.remove(&dead);
        }
    }
}
