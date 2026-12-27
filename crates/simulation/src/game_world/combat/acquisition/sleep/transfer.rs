//! A standing army can keep its exact watches when it changes owner.
//! Check the new owner's enemies once per watched chunk. Moving troops,
//! changed sight and stand-ground ranges use the normal acquisition path.
use super::*;

impl Quiet {
    pub(super) fn exact_near(
        &self,
        chunk: ChunkCoord,
        skip: Option<PlayerId>,
        near: &mut Vec<(PlayerId, EntityId)>,
    ) {
        let range = (chunk, PlayerId(0))..=(chunk, PlayerId(u16::MAX));
        for (&(_, player), ids) in self.chunks.range(range) {
            if Some(player) != skip {
                near.extend(ids.iter().map(|&id| (player, id)));
            }
        }
    }

    fn pass_chunk(&mut self, chunk: ChunkCoord, from: PlayerId, to: PlayerId, n: usize) {
        let key = (chunk, from);
        let Some(mut passing) = self.chunks.remove(&key) else {
            return;
        };
        // Ships and other specialists can still be watching for the old
        // owner. Keep just those ids on the old list until they too pass.
        if passing.len() != n {
            let staying = passing
                .extract_if(.., |id| {
                    self.jobs.get(id).is_some_and(|job| job.player == from)
                })
                .collect();
            self.chunks.insert(key, staying);
        }
        debug_assert_eq!(passing.len(), n);
        self.chunks
            .entry((chunk, to))
            .or_default()
            .append(&mut passing);
    }
}

impl GameWorld {
    pub(crate) fn transfer_watches(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        army: &[EntityId],
    ) -> Vec<EntityId> {
        let mut refile = aoe_map::FastMap::default();
        let mut awake = Vec::new();
        for &id in army {
            let Some(job) = self.combat.quiet.jobs.get(&id) else {
                self.combat.quiet.wake_now(id);
                awake.push(id);
                continue;
            };
            let stance = self.units[self.lookup[&id]].state.stance;
            if job.roaming.is_some()
                || stance == aoe_core::CombatStance::StandGround
                || job.chunks.iter().any(|&chunk| {
                    refile
                        .entry(chunk)
                        .or_insert_with(|| {
                            let unsafe_area =
                                self.enemies_present(&self.chunks.presence, chunk, to)
                                    || self.enemies_present(
                                        &self.vision.building_chunks,
                                        chunk,
                                        to,
                                    );
                            (unsafe_area, 0_usize)
                        })
                        .0
                })
            {
                self.combat.quiet.wake_now(id);
                awake.push(id);
                continue;
            }
            // Any change to a disc has already woken its exact sleeper.
            for chunk in &job.chunks {
                refile.entry(*chunk).or_default().1 += 1;
            }
            if let Some(job) = self.combat.quiet.jobs.get_mut(&id) {
                job.player = to;
                #[cfg(test)]
                {
                    job.source.player = to;
                }
            }
        }
        // Independent, disjoint ordered sets. No action depends on the
        // order in which the chunk keys are replaced.
        for (chunk, (_, n)) in refile {
            if n > 0 {
                self.combat.quiet.pass_chunk(chunk, from, to, n);
            }
        }
        awake
    }
}
