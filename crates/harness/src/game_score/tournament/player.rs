//! The maintained players of the nightly benchmark.
use super::BoxError;
use aoe_ai::{Brain, program::BrainPlayer};

/// Forward the maintained player’s own decisions, including diplomacy.
struct Maintained(Box<dyn aoe_sdk::program::Player + Send + Sync>);

impl aoe_sdk::program::Player for Maintained {
    fn decide(
        &mut self,
        world: &aoe_sdk::World,
        events: &[aoe_sdk::Event],
        orders: &mut aoe_sdk::program::Orders,
    ) {
        self.0.decide(world, events, orders);
    }
}

pub(crate) fn play(id: &str) -> Result<(), BoxError> {
    use aoe_ai::levels::{LEVELS, Play};
    let entry = LEVELS
        .iter()
        .find(|e| e.id == id)
        .ok_or("unknown maintained AI")?;
    match entry.play {
        Play::Brain(make) => aoe_sdk::program::play(&mut BrainPlayer(Brain::new(make())))?,
        Play::Player { make, .. } => aoe_sdk::program::play(&mut Maintained(make()))?,
        Play::Pool { .. } => return Err("expected a maintained AI".into()),
    }
    Ok(())
}
