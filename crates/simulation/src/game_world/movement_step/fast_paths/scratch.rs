//! What the movement phase keeps from tick to tick so as not to allocate it, and
//! the players' values its workers read.
use crate::game_world::movement_step::FastStep;
use crate::{GameWorld, PlayerEconomy};
use aoe_core::{EntityId, PlayerId};

/// Per-tick dense lookups that replace ordered-map reads on the per-mover path.
#[derive(Debug, Default)]
pub(in crate::game_world::movement_step) struct Tables {
    /// Owner economy by player id; players past the table use the map.
    pub(in crate::game_world::movement_step) economies: Vec<Option<PlayerEconomy>>,
    pub(in crate::game_world::movement_step) neighbor_radius: [i32; 2],
    pub(in crate::game_world::movement_step) group_step_bound: i32,
    /// Static answers live only for one immutable group proposal batch.
    pub(in crate::game_world::movement_step) sealed_cells:
        aoe_map::FastMap<(aoe_core::TileCoord, u16), bool>,
}

impl Tables {
    /// Refresh player values and immutable geometry. Job ownership is read
    /// only for the mover whose task a proposal may change.
    pub(in crate::game_world::movement_step) fn refresh(
        &mut self,
        world: &GameWorld,
        group_phase: bool,
    ) {
        if group_phase {
            self.sealed_cells.clear();
            self.neighbor_radius = world.collisions.maximum_radii();
            self.group_step_bound = world.formation_step_bound();
        }
        self.economies.clear();
        for economy in world.players().filter(|p| usize::from(p.player.0) < 4_096) {
            let at = usize::from(economy.player.0);
            if at >= self.economies.len() {
                self.economies.resize(at + 1, None);
            }
            self.economies[at] = Some(economy);
        }
        world
            .passes
            .record(crate::game_world::Pass::TablesRefresh, 0);
    }

    pub(in crate::game_world::movement_step) fn economy(
        &self,
        world: &GameWorld,
        player: PlayerId,
    ) -> Option<PlayerEconomy> {
        match self.economies.get(usize::from(player.0)) {
            Some(found) => *found,
            None => world.player_economy(player),
        }
    }
}

/// Non-canonical high-water buffers shared by successive movement ticks.
#[derive(Debug, Default)]
pub(crate) struct Scratch {
    pub(crate) group_phase: bool,
    pub(crate) movers: Vec<EntityId>,
    pub(crate) still_moving: Vec<EntityId>,
    /// The dirty bits of the tick's changed ids (`collect_changed`).
    pub(crate) changed: crate::game_world::IdSet,
    pub(crate) proposals: Vec<Option<FastStep>>,
    /// Groups' paces for the movers' loop (`prepare_anchor_paces`).
    pub(crate) paces: Vec<(EntityId, crate::game_world::formation::AnchorPace)>,
    pub(in crate::game_world::movement_step) tables: Tables,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::game_world::movement_step) jobs: Vec<usize>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::game_world::movement_step) turns: Vec<usize>,
}

impl Scratch {
    pub(in crate::game_world::movement_step) fn proposal(
        &mut self,
        turn: usize,
    ) -> Option<&mut Option<FastStep>> {
        #[cfg(not(target_arch = "wasm32"))]
        let slot = *self.turns.get(turn)?;
        #[cfg(target_arch = "wasm32")]
        let slot = turn;
        self.proposals.get_mut(slot)
    }

    pub(crate) fn take_step(&mut self, turn: usize) -> Option<FastStep> {
        self.proposal(turn)?.take()
    }
}
