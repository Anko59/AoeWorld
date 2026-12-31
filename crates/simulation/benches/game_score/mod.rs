//! The part of the harness's `game_score` that the shared movement workload
//! calls, for the benches that compile that workload by path.
pub mod staging {
    use aoe_core::PlayerId;
    use aoe_simulation::GameWorld;

    /// Fills the store of `player` with all the food that keeps: unfed
    /// soldiers desert.
    pub fn feed(world: &mut GameWorld, player: PlayerId) {
        let ten_minutes = world.food_upkeep(player).0.saturating_mul(10);
        world.provision(player, ten_minutes.max(aoe_core::FOOD_SPOIL_FLOOR));
    }
}
