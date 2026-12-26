//! Marching fighters sleep too (#978 4.1). A roaming proof covers the
//! fighter's look from any point of the chunk it stands in: no unit or
//! building of another player in the chunks round it. Its steps inside the
//! chunk keep the proof; leaving the chunk (`Quiet::arrive`), a new sight
//! (`Quiet::sighted`), or another player arriving round it ends it. Other
//! events about the fighter (an order, a change of motion, a target) are
//! checked at the next pass, since most leave it marching where it was. On
//! asia-11 (231k units) 25k such marchers looked at an empty neighbourhood
//! every tick before.
use super::super::targeting::TargetArea;
use crate::{GameUnit, GameWorld};
use aoe_core::{ChunkCoord, EntityId, PlayerId, SPATIAL_CHUNK_TILES, TileRect};
use std::collections::{BTreeMap, BTreeSet};

/// A roaming sleeper's chunk and the sight its proof was made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Roam {
    pub(super) home: ChunkCoord,
    pub(super) los: u8,
}

/// Roaming sleepers by home chunk, ordered by owner so that an arrival of
/// the only owner there reads two entries, and the events to check.
#[derive(Debug, Default)]
pub(crate) struct Roaming {
    homes: BTreeMap<ChunkCoord, BTreeSet<(PlayerId, EntityId)>>,
    pub(super) verify: Vec<(EntityId, Roam)>,
    /// Re-homed since the last combat tick (a statistic).
    pub(crate) rehomed: u32,
    /// Roaming sleepers woken by a hostile arrival, a new sight, an event.
    pub(crate) woken: [u32; 3],
}

impl Roaming {
    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{set, tree, vector};
        tree(&self.homes) + self.homes.values().map(set).sum::<usize>() + vector(&self.verify)
    }

    pub(super) fn join(&mut self, id: EntityId, roam: Roam, player: PlayerId) {
        self.homes
            .entry(roam.home)
            .or_default()
            .insert((player, id));
    }

    pub(super) fn leave(&mut self, id: EntityId, roam: Roam, player: PlayerId) {
        if let Some(home) = self.homes.get_mut(&roam.home) {
            home.remove(&(player, id));
            if home.is_empty() {
                self.homes.remove(&roam.home);
            }
        }
    }

    /// The roaming sleepers whose proof reads `chunk` (their home is one of
    /// the chunks round it), but for those of `arrival`, with their owners.
    pub(super) fn near(
        &self,
        chunk: ChunkCoord,
        arrival: Option<PlayerId>,
        out: &mut Vec<(PlayerId, EntityId)>,
    ) {
        if self.homes.is_empty() {
            return;
        }
        for y in chunk.y - 1..=chunk.y + 1 {
            for x in chunk.x - 1..=chunk.x + 1 {
                let Some(home) = self.homes.get(&ChunkCoord { x, y }) else {
                    continue;
                };
                let alone = |p: Option<&(PlayerId, EntityId)>| p.map(|e| e.0) == arrival;
                if arrival.is_some() && alone(home.first()) && alone(home.last()) {
                    continue;
                }
                out.extend(home.iter().filter(|e| Some(e.0) != arrival));
            }
        }
    }
}

impl GameWorld {
    /// The tiles a look with this sight reads from any point of `u`'s chunk,
    /// or `None` when they reach past the chunks round it.
    fn roaming_bounds(&self, u: &GameUnit, area: &TargetArea) -> Option<TileRect> {
        let size = SPATIAL_CHUNK_TILES;
        let home = ChunkCoord::from_position(u.position);
        let radius = area
            .sight
            .div_euclid(i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE)) as i32
            + 1;
        (radius <= size).then(|| {
            TileRect::from_xywh(
                home.x * size - radius,
                home.y * size - radius,
                size + 2 * radius,
                size + 2 * radius,
            )
            .clamp(self.config.width_tiles, self.config.height_tiles)
        })
    }

    /// A marching seeker whose look found nothing sleeps while no other
    /// player is in reach of its look from anywhere in its chunk. Returns
    /// whether it fell asleep.
    pub(in crate::game_world::combat) fn sleep_roaming_acquisition(
        &mut self,
        u: &GameUnit,
        view: Option<(TargetArea, u8)>,
    ) -> bool {
        let Some((area, los)) = view.or_else(|| self.acquisition_view(u)) else {
            return false;
        };
        let roam = Roam {
            home: ChunkCoord::from_position(u.position),
            los,
        };
        let Some(bounds) = self.roaming_bounds(u, &area) else {
            return false;
        };
        if !self.roams_quietly(u, roam) || !self.quiet_region(u.player, bounds) {
            return false;
        }
        self.sleep_roaming(u, roam);
        true
    }

    /// Whether the seeker may march on asleep: its proof still stands for
    /// what it is and where it is, and it still marches.
    fn roams_quietly(&self, u: &GameUnit, roam: Roam) -> bool {
        (u.moving || u.planning) && self.roam_holds(u, roam)
    }

    /// The roaming proof but for the sight, which `Quiet::sighted` checks.
    /// A sleeper that stops without an event (a formation parking its
    /// members) keeps it: its look from where it stands is inside the proven
    /// region, and the next event about it is checked.
    fn roam_holds(&self, u: &GameUnit, roam: Roam) -> bool {
        u.hp > 0
            && !u.auto_scout
            && u.stance != aoe_core::CombatStance::NoAttack
            && !u.kind.is_naval()
            && !self.embarked(u.id)
            && !self.combat.attackers.contains_key(&u.id)
            && ChunkCoord::from_position(u.position) == roam.home
    }

    /// Wakes the sleepers near `chunk` that an arrival of `arrival` is a
    /// threat to: their proofs read enemies only, so an ally or a neutral
    /// passing by ends none. The first arrival of a player there wakes all it
    /// can: nobody falls asleep before the next acquisition pass, so the rest
    /// of its army finds nobody left to wake.
    pub(crate) fn wake_chunk_for(&mut self, chunk: ChunkCoord, arrival: PlayerId) {
        if !self.combat.quiet.alarmed.insert((chunk, arrival)) {
            return;
        }
        let near = self.combat.quiet.sleepers_near(chunk, arrival);
        let mut last = None;
        for (player, id) in near {
            let hostile = match last {
                Some((p, hostile)) if p == player => hostile,
                _ => self.is_enemy(player, arrival),
            };
            last = Some((player, hostile));
            if hostile {
                self.combat.quiet.alarm(id);
            }
        }
    }

    /// A unit entering a chunk wakes itself, unless it sleeps on a roaming
    /// proof that holds there too, and the other players' sleepers near it.
    /// Leaving a chunk cannot end a proof.
    pub(crate) fn quiet_arrival(&mut self, index: usize, bucket: ChunkCoord) {
        let arrived = self.units[index].state;
        if !self.rehome_roaming(index, bucket) {
            self.combat.quiet.wake_now(arrived.id);
        }
        self.wake_chunk_for(bucket, arrived.player);
    }

    /// A sleeping marcher stepped into `bucket`: its proof is the region round
    /// the new chunk, which the chunk summaries answer without a turn. It is
    /// filed there when no other player is in reach, else it wakes to look.
    /// Returns whether it stayed asleep.
    fn rehome_roaming(&mut self, index: usize, bucket: ChunkCoord) -> bool {
        let u = self.units[index].state;
        let Some(old) = self.combat.quiet.roam_of(u.id) else {
            return false;
        };
        let roam = Roam {
            home: bucket,
            ..old
        };
        let kept = self.unit_observer(&u).map(|o| o.2) == Some(old.los)
            && self.roam_holds(&u, roam)
            && self
                .acquisition_area(&u)
                .and_then(|area| self.roaming_bounds(&u, &area))
                .is_some_and(|bounds| self.quiet_region(u.player, bounds));
        if kept {
            self.combat.quiet.refile_roaming(u.id, old, roam);
        }
        kept
    }

    /// Wakes the roaming sleepers an event about themselves made stale.
    pub(in crate::game_world::combat) fn verify_roaming(&mut self) {
        if self.combat.quiet.roaming.verify.is_empty() {
            return;
        }
        let mut events = std::mem::take(&mut self.combat.quiet.roaming.verify);
        events.sort_unstable_by_key(|&(id, _)| id);
        events.dedup_by_key(|&mut (id, _)| id);
        for (id, roam) in events {
            if self.unit(id).is_some_and(|u| self.roams_quietly(&u, roam)) {
                continue;
            }
            // The event may predate a wake and a new sleep: judge that one.
            let Some(now) = self.combat.quiet.roam_of(id) else {
                continue;
            };
            if now != roam && self.unit(id).is_some_and(|u| self.roams_quietly(&u, now)) {
                continue;
            }
            self.combat.quiet.wake_now(id);
        }
    }

    #[cfg(test)]
    pub(super) fn assert_roaming(&self, u: &GameUnit, roam: Roam) {
        let area = self
            .acquisition_area(u)
            .expect("missed wake: roaming observer");
        let bounds = self.roaming_bounds(u, &area);
        assert!(
            self.roam_holds(u, roam)
                && self.unit_observer(u).map(|o| o.2) == Some(roam.los)
                && bounds.is_some_and(|bounds| self.quiet_region(u.player, bounds)),
            "missed wake: roaming {:?} {roam:?}",
            u.id
        );
        assert!(
            self.combat.quiet.roaming.homes[&roam.home].contains(&(u.player, u.id)),
            "missed wake: roaming {:?} filed",
            u.id
        );
    }
}
