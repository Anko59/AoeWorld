//! Where a match means to start its seats, before any village is placed.
use super::{MatchError, TileCoord, land, match_ideals};
use aoe_simulation::{GameWorld, GameWorldError, LandMasses, Terrain};

pub(in crate::gameplay_match) struct Plan {
    pub(super) side: i32,
    pub(super) masses: Option<LandMasses>,
    pub(super) regions: Vec<Vec<TileCoord>>,
    /// One per seat, in seat order.
    pub(in crate::gameplay_match) ideals: Vec<TileCoord>,
}

impl Plan {
    pub(in crate::gameplay_match) fn new(
        world: &GameWorld,
        count: usize,
        seed: Option<u64>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, MatchError> {
        let side = world.config().width_tiles.max(world.config().height_tiles);
        let masses = world
            .terrain()
            .land_masses(world.config(), cancelled)
            .map_err(GameWorldError::Environment)?;
        let regions = masses.as_ref().map(LandMasses::regions).unwrap_or_default();
        let ideals = match (&masses, world.terrain()) {
            (Some(masses), Terrain::Map { generator, .. }) => {
                let welcome = land::welcome(generator, masses, &regions, cancelled)
                    .map_err(GameWorldError::Environment)?;
                land::ideals(masses, &regions, welcome.as_deref(), side, count, seed)
                    .ok_or(MatchError::NoStart(0))?
            }
            (_, Terrain::Uniform(_)) => match_ideals(side, count, seed),
            _ => return Err(MatchError::NoStart(0)),
        };
        Ok(Self {
            side,
            masses,
            regions,
            ideals,
        })
    }
}
