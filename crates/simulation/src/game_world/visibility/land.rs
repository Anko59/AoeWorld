//! Clip known holding runs using sparse exploration words, not a viewer-wide scan.
use crate::{GameWorld, HoldingSpan};
use aoe_core::PlayerId;
impl GameWorld {
    /// Last sightings only; no live-world scan or visibility probes per viewer.
    pub(crate) fn remembered_land_buildings(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = &crate::GameBuilding> {
        self.vision
            .players
            .get(&player)
            .into_iter()
            .flat_map(|v| v.remembered.values())
            .filter(move |b| b.player != player)
    }
    pub(crate) fn clip_land_span(
        &self,
        player: PlayerId,
        span: HoldingSpan,
        out: &mut Vec<HoldingSpan>,
    ) {
        let Some(vision) = self.vision.players.get(&player) else {
            return;
        };
        let mut x = span.x0;
        while x < span.x1 {
            let end = span.x1.min((x.div_euclid(32) + 1) * 32);
            if let Some(words) = vision
                .explored
                .get(&(x.div_euclid(32), span.y.div_euclid(32)))
            {
                let index = (span.y.rem_euclid(32) * 32 + x.rem_euclid(32)) as usize;
                let mut bits =
                    ((words[index / 64] >> (index % 64)) & ((1u64 << (end - x)) - 1)) as u32;
                let mut offset = x;
                while bits != 0 {
                    let skip = bits.trailing_zeros();
                    bits >>= skip;
                    offset += skip as i32;
                    let count = bits.trailing_ones();
                    out.push(HoldingSpan {
                        x0: offset,
                        x1: offset + count as i32,
                        ..span
                    });
                    if count == 32 {
                        break;
                    }
                    bits >>= count;
                    offset += count as i32;
                }
            }
            x = end;
        }
    }
}

impl GameWorld {
    /// Whether any other player this one is hostile to has a living unit or a
    /// building tile anywhere: a read of the per-seat totals the chunk
    /// presence indexes keep, not of the world.
    pub(crate) fn enemy_exists(&self, player: PlayerId) -> bool {
        self.chunks
            .presence
            .present_players()
            .chain(self.vision.building_chunks.present_players())
            .any(|owner| owner != player && self.is_enemy(player, owner))
    }

    /// Whether `player` knows of an enemy: with fog off everything is in
    /// sight, so an enemy anywhere is known; otherwise a remembered building
    /// or an enemy unit in sight. Never scans the player's own forces.
    pub(crate) fn knows_enemy(&self, player: PlayerId) -> bool {
        if self.vision.disabled {
            return self.enemy_exists(player);
        }
        if self
            .remembered_land_buildings(player)
            .any(|b| self.is_enemy(player, b.player))
        {
            return true;
        }
        // Unit sightings have no memory. Read only the owner's current fog
        // chunks, skipping those with no foreign presence, and all of them
        // while no enemy lives.
        self.enemy_exists(player)
            && self.vision.players.get(&player).is_some_and(|fog| {
                fog.visible.iter().any(|(&(x, y), sight)| {
                    let chunk = aoe_core::ChunkCoord { x, y };
                    self.chunks.presence.others(chunk, player)
                        && self.chunks.get(&chunk).is_some_and(|ids| {
                            ids.iter().any(|&id| {
                                self.is_enemy(player, self.lookup.bucket_owner(id))
                                    && sight.counts[super::state::counter_index(
                                        self.units[self.lookup[&id]].state.position.tile_floor(),
                                    )
                                    .1] > 0
                                    && self.units[self.lookup[&id]].state.hp > 0
                                    && self.unit_visible_to(player, id)
                            })
                        })
                })
            })
    }
}
