use super::*;

impl super::super::Economy {
    pub(crate) fn hash_generals(&self, hash: &mut blake3::Hasher) {
        if self.generals.commands.is_empty() {
            return;
        }
        hash.update(b"generals");
        hash.update(&(self.generals.commands.len() as u64).to_le_bytes());
        for (id, command) in &self.generals.commands {
            hash.update(&id.0.to_le_bytes());
            hash.update(&[
                command.wanted,
                command.captains.len() as u8,
                command.lost.len() as u8,
                command.pending.len() as u8,
                command.held.len() as u8,
                command.retry.len() as u8,
            ]);
            match command.order {
                None => {
                    hash.update(&[0]);
                }
                Some(GeneralOrder::Move(at)) => {
                    hash.update(&[1]);
                    point(hash, Some(at));
                }
                Some(GeneralOrder::Defeat(foe)) => {
                    hash.update(&[2]);
                    hash.update(&foe.0.to_le_bytes());
                }
                Some(GeneralOrder::Form { captains, gather }) => {
                    hash.update(&[3, captains]);
                    point(hash, Some(gather));
                }
            }
            hash.update(&command.scout.to_le_bytes());
            hash.update(&command.contact.map_or(u32::MAX, |id| id.0).to_le_bytes());
            point(hash, command.journey);
            hash.update(&(command.waypoints.len() as u64).to_le_bytes());
            for &to in &command.waypoints {
                point(hash, Some(to));
            }
            for (captain, last) in &command.captains {
                hash.update(&captain.0.to_le_bytes());
                point(hash, *last);
            }
            for (captain, &(to, tick)) in &command.retry {
                hash.update(&captain.0.to_le_bytes());
                point(hash, Some(to));
                hash.update(&tick.to_le_bytes());
            }
            for (castle, serial) in &command.pending {
                hash.update(&castle.0.to_le_bytes());
                hash.update(&serial.to_le_bytes());
            }
            for captain in &command.held {
                hash.update(&captain.0.to_le_bytes());
            }
            for dead in &command.lost {
                hash.update(&dead.0.to_le_bytes());
            }
        }
    }
}

fn point(hash: &mut blake3::Hasher, at: Option<WorldPosition>) {
    hash.update(&[u8::from(at.is_some())]);
    if let Some(at) = at {
        hash.update(&at.x.to_le_bytes());
        hash.update(&at.y.to_le_bytes());
    }
}

impl GameWorld {
    /// Rebuild links after company ownership, waiting armies and queues exist.
    /// A snapshot cut can omit a Captain, the Castle or the whole waiting company.
    pub(crate) fn restore_general(&mut self, unit: GameUnit, saved: &Command) -> bool {
        if unit.kind != UnitKind::General
            || unit.hp == 0
            || !aoe_core::general_roster_fits(saved.captains.len(), saved.pending.len())
            || usize::from(saved.wanted) > GENERAL_ARMIES
            || saved.waypoints.len() >= Self::move_queue_width()
            || saved
                .waypoints
                .iter()
                .any(|&to| !self.config.valid_map_position(to))
            || saved.lost.len() > usize::from(saved.wanted)
            || saved.order.is_some_and(|o| {
                !o.valid_for(unit.player)
                    || o.destination()
                        .is_some_and(|at| !self.config.valid_map_position(at))
            })
        {
            return false;
        }
        let mut c = saved.clone();
        c.captains.retain(|&id, _| {
            self.economy.captains.armies.contains_key(&id)
                && self
                    .unit(id)
                    .is_none_or(|u| u.hp > 0 && u.player == unit.player)
        });
        c.held.retain(|id| c.captains.contains_key(id));
        c.retry.retain(|id, (to, _)| {
            c.captains.contains_key(id) && self.config.valid_map_position(*to)
        });
        c.pending.retain(|&id, serial| {
            self.building(id).is_some_and(|b| {
                b.player == unit.player
                    && b.kind == BuildingKind::Castle
                    && b.production_queue.front().is_some_and(|head| {
                        head.id == *serial && head.kind.unit() == Some(UnitKind::Captain)
                    })
            })
        });
        c.lost.retain(|id| {
            self.economy
                .captains
                .vacancies
                .get(id)
                .is_some_and(|army| army.player == unit.player)
        });
        let m = &mut self.economy.generals;
        for &id in c.captains.keys() {
            if m.leaders.insert(id, unit.id).is_some() {
                return false;
            }
        }
        for &id in c.pending.keys() {
            if m.castles.insert(id, unit.id).is_some() {
                return false;
            }
        }
        for &id in &c.lost {
            if m.fallen.insert(id, unit.id).is_some() {
                return false;
            }
        }
        m.commands.insert(unit.id, c);
        true
    }
}
