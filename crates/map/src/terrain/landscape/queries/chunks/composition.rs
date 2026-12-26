//! Terrain, scenery and rock placement share one composition memo.
use super::*;
use crate::terrain::relief;

pub(super) struct Composition<'a, const N: usize, const W: usize> {
    pub(super) generator: &'a MapChunkGenerator,
    pub(super) memo: &'a memo::Memo<'a, N, W>,
    pub(super) policy_at: &'a dyn Fn(TileCoord, Tile) -> LandscapePolicy,
    pub(super) reserved_at: &'a dyn Fn(TileCoord) -> Reservations,
    pub(super) cancelled: &'a dyn Fn() -> bool,
    pub(super) memoize_rocks: bool,
    /// Which corners of the summit lattice carry a mountain, once asked.
    pub(super) mountains: std::cell::RefCell<std::collections::BTreeMap<(i32, i32), bool>>,
}

impl<const N: usize, const W: usize> Composition<'_, N, W> {
    fn policy(
        &self,
        position: TileCoord,
        base: Tile,
    ) -> Result<LandscapePolicy, EnvironmentPageError> {
        let mut policy = (self.policy_at)(position, base);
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

    pub(super) fn mountain_anchor(&self, at: TileCoord) -> Result<bool, EnvironmentPageError> {
        if at.x.rem_euclid(relief::LATTICE) != 0 || at.y.rem_euclid(relief::LATTICE) != 0 {
            return Ok(false);
        }
        if let Some(&known) = self.mountains.borrow().get(&(at.x, at.y)) {
            return Ok(known);
        }
        let found = dressing::mountain_anchor(
            self.generator,
            self.memo,
            at,
            &|at| self.sample(at),
            &|at| self.reservations(at),
        )?;
        self.mountains.borrow_mut().insert((at.x, at.y), found);
        Ok(found)
    }

    /// Whether a mountain stands near enough to have gathered this loose rock.
    fn beside_mountain(&self, at: TileCoord) -> Result<bool, EnvironmentPageError> {
        let reach = dressing::MOUNTAIN_CLEARING;
        for y in at.y - reach..=at.y + reach {
            for x in at.x - reach..=at.x + reach {
                if self.mountain_anchor(TileCoord::new(x, y))? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The summit whose mountain covers a tile.
    pub(super) fn mountain_over(
        &self,
        position: TileCoord,
    ) -> Result<Option<TileCoord>, EnvironmentPageError> {
        for at in dressing::mountain_footprint(position) {
            if self.mountain_anchor(at)? {
                return Ok(Some(at));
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

    /// What stands on the anchor of a pile, and which mountain piece it is. A
    /// loose rock inside a mountain only blocks.
    pub(super) fn pile(
        &self,
        position: TileCoord,
        terrain: Tile,
        roll: u64,
    ) -> Result<(Option<DecorationFamily>, Option<u8>), EnvironmentPageError> {
        Ok(match self.mountain_over(position)? {
            Some(summit) if summit == position => {
                let piece = relief::mountain_piece(terrain.material, terrain.biome, roll >> 8);
                (Some(DecorationFamily::Mountain), Some(piece))
            }
            Some(_) => (None, None),
            None if terrain.material == GroundMaterial::Snow => {
                (Some(DecorationFamily::SnowStone), None)
            }
            None => (Some(DecorationFamily::Stone), None),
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
        let mountain = self.mountain_over(position)?;
        Ok((mountain == Some(position), coverage.1 || mountain.is_some()))
    }
}
