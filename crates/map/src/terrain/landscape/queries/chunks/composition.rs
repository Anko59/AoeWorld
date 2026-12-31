//! Terrain, scenery and rock placement share one composition memo.
use super::*;
use crate::terrain::relief::{self, GROUP_REACH, Group, Peak};

/// What stands on the anchor of a pile, and for a mountain its piece and its
/// size with the mirror bit.
type Pile = (Option<DecorationFamily>, Option<(u8, u8)>);

pub(super) struct Composition<'a, const N: usize, const W: usize> {
    pub(super) generator: &'a MapChunkGenerator,
    pub(super) memo: &'a memo::Memo<'a, N, W>,
    pub(super) policy_at: &'a dyn Fn(TileCoord, Tile) -> LandscapePolicy,
    pub(super) reserved_at: &'a dyn Fn(TileCoord) -> Reservations,
    pub(super) cancelled: &'a dyn Fn() -> bool,
    pub(super) memoize_rocks: bool,
    /// The mountains around each corner of the summit lattice, once asked.
    pub(super) mountains: std::cell::RefCell<std::collections::BTreeMap<(i32, i32), Group>>,
}

impl<const N: usize, const W: usize> Composition<'_, N, W> {
    fn policy(
        &self,
        position: TileCoord,
        base: Tile,
    ) -> Result<LandscapePolicy, EnvironmentPageError> {
        let mut policy = (self.policy_at)(position, base);
        if self.generator.sculpted {
            return self.sculpted_policy(position, base, policy);
        }
        // Explicit temperate-summer model policy, not reconstructed climate
        // evidence. Keep all source heights/corners and passability intact.
        if policy.support_per_thousand <= 1000
            && matches!(
                base.biome,
                Biome::Temperate | Biome::Boreal | Biome::Woodland | Biome::Steppe
            )
            && base.geographic_height_centimeters >= 230_000
        {
            policy.support_per_thousand = 0;
        }
        // No forest on snow or bare rock, wherever the snow line is.
        if policy.support_per_thousand <= 1000 && self.memo.cover(position, base)?.is_some() {
            policy.support_per_thousand = 0;
        }
        Ok(policy)
    }

    /// Forests of recipe 6: thick in the valleys and on the slopes of every
    /// range the climate lets trees grow, whatever was cleared there, thinning
    /// to none at the treeline and on bare rock and snow.
    fn sculpted_policy(
        &self,
        position: TileCoord,
        base: Tile,
        mut policy: LandscapePolicy,
    ) -> Result<LandscapePolicy, EnvironmentPageError> {
        if policy.support_per_thousand > 1000 {
            return Ok(policy);
        }
        let height = base.geographic_height_centimeters;
        let lie = self.generator.lie(position, height, self.cancelled)?;
        // The drawn height, so that woods thin toward the peaks.
        let drawn = self
            .generator
            .shaped_height(position.x, position.y, self.cancelled)?
            .unwrap_or(i64::from(height));
        let support = self.generator.treeline_support(position, drawn);
        policy.support_per_thousand = policy.support_per_thousand.min(support);
        if lie.rugged >= 25 && self.memo.cover(position, base)?.is_none() {
            policy.wildness_per_thousand = Some(560 + lie.rugged as u16 * 3);
        } else if self.memo.cover(position, base)?.is_some() {
            policy.support_per_thousand = 0;
        }
        Ok(policy)
    }

    pub(super) fn reservations(
        &self,
        position: TileCoord,
    ) -> Result<Reservations, EnvironmentPageError> {
        self.memo.reservations_with(position, || {
            let mut reservations = (self.reserved_at)(position);
            reservations.resource_approach |= self.memo.reserved(position)?;
            reservations.shore |= matches!(
                self.memo.shore(position)?,
                memo::Shore::Beach | memo::Shore::Bank
            );
            Ok(reservations)
        })
    }

    pub(super) fn sample(
        &self,
        at: TileCoord,
    ) -> Result<Option<(LandscapeSample, Tile)>, EnvironmentPageError> {
        let memo = self.memo;
        memo.landscape(at, || {
            // The policy cannot fail in the evaluation: its error waits here.
            let failed = std::cell::Cell::new(None);
            let sample = self.generator.evaluate_landscape_inner_with_base(
                at,
                &|position, base| {
                    self.policy(position, base).unwrap_or_else(|error| {
                        failed.set(Some(error));
                        (self.policy_at)(position, base)
                    })
                },
                &|position| self.reservations(position),
                self.cancelled,
                memo,
            )?;
            failed.into_inner().map_or(Ok(sample), Err)
        })
    }

    /// The mountains around a corner of the summit lattice; empty without a
    /// summit, or where its own mountain does not fit.
    pub(super) fn group(&self, summit: TileCoord) -> Result<Group, EnvironmentPageError> {
        if let Some(&known) = self.mountains.borrow().get(&(summit.x, summit.y)) {
            return Ok(known);
        }
        let mut group = Group::default();
        if self.generator.landscape_in_bounds(summit)
            && self.generator.summit_at(summit, self.cancelled)?
        {
            group = self.generator.group_around(summit, self.cancelled)?;
            for slot in 0..group.len() {
                let fits = match group[slot] {
                    Some(piece) => dressing::peak_fits(
                        self.generator,
                        self.memo,
                        piece,
                        &|at| self.sample(at),
                        &|at| self.reservations(at),
                    )?,
                    None => continue,
                };
                if fits {
                    continue;
                }
                if slot == 0 {
                    group = Group::default();
                    break;
                }
                group[slot] = None;
            }
        }
        self.mountains
            .borrow_mut()
            .insert((summit.x, summit.y), group);
        Ok(group)
    }

    /// Whether mountains stand near enough to have gathered this loose rock.
    fn beside_mountain(&self, at: TileCoord) -> Result<bool, EnvironmentPageError> {
        for summit in dressing::summits_near(at, at, dressing::MOUNTAIN_CLEARING) {
            if self.group(summit)?[0].is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The piece of a group that covers a tile, and where it stands.
    fn peak_over(
        &self,
        position: TileCoord,
    ) -> Result<Option<(TileCoord, Peak)>, EnvironmentPageError> {
        for summit in dressing::summits_near(position, position, GROUP_REACH) {
            for (at, peak) in self.group(summit)?.into_iter().flatten() {
                if (at.x - position.x).abs().max((at.y - position.y).abs()) <= peak.reach() {
                    return Ok(Some((at, peak)));
                }
            }
        }
        Ok(None)
    }

    pub(super) fn rock_anchor(&self, at: TileCoord) -> Result<bool, EnvironmentPageError> {
        Ok(dressing::rock_anchor(
            self.generator,
            self.memo,
            at,
            &|at| self.sample(at),
            &|at| self.reservations(at),
        )? && !self.beside_mountain(at)?)
    }

    /// What stands here. A loose rock inside a mountain only blocks.
    pub(super) fn pile(
        &self,
        position: TileCoord,
        terrain: Tile,
        roll: u64,
    ) -> Result<Pile, EnvironmentPageError> {
        let loose = if terrain.material == GroundMaterial::Snow {
            DecorationFamily::SnowStone
        } else {
            DecorationFamily::Stone
        };
        Ok(match self.peak_over(position)? {
            Some((at, _)) if at != position => (None, None),
            None | Some((_, Peak::Rocks)) => (Some(loose), None),
            Some((_, peak)) => {
                let piece = relief::mountain_piece(terrain.material, terrain.biome, roll >> 8);
                let mirrored = (roll >> 20) as u8 & 1;
                (
                    Some(DecorationFamily::Mountain),
                    Some((piece, peak as u8 | mirrored << 2)),
                )
            }
        })
    }

    pub(super) fn rock_coverage(
        &self,
        position: TileCoord,
    ) -> Result<(bool, bool), EnvironmentPageError> {
        // Prefer the centre for the art, then stop at the first covering pile.
        let anchors = || {
            std::iter::once(position)
                .chain(dressing::rock_footprint(position).filter(|at| *at != position))
        };
        let memoize = cfg!(not(target_arch = "wasm32")) && self.memoize_rocks;
        let mut cached = [None; dressing::ROCK_TILES];
        if memoize && let Ok(memo) = self.generator.derived.point.lock() {
            for (slot, at) in cached.iter_mut().zip(anchors()) {
                *slot = memo.get_rock(at);
            }
        }
        let mut updates = [None; dressing::ROCK_TILES];
        let mut coverage = (false, false);
        for ((at, known), update) in anchors().zip(cached).zip(&mut updates) {
            let rock = match known {
                Some(rock) => rock,
                None => {
                    let rock = self.rock_anchor(at)?;
                    *update = Some((at, rock));
                    rock
                }
            };
            if rock {
                coverage = (at == position, true);
                break;
            }
        }
        // Never hold the cache lock during terrain or provider queries.
        if memoize
            && updates.iter().any(Option::is_some)
            && let Ok(mut memo) = self.generator.derived.point.lock()
        {
            for (at, rock) in updates.into_iter().flatten() {
                memo.insert_rock(at, rock);
            }
        }
        if coverage.0 {
            return Ok(coverage);
        }
        let peak = self.peak_over(position)?;
        Ok((
            peak.is_some_and(|(at, _)| at == position),
            coverage.1 || peak.is_some(),
        ))
    }
}
