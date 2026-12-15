//! The diffusion discounts a viewer's own report carries (`research_discounts`).
use aoe_core::PlayerId;
use aoe_protocol::{ResearchDiscount, Tech};
use aoe_simulation::GameWorld;

pub(super) fn research_discounts(world: &GameWorld, viewer: PlayerId) -> Vec<ResearchDiscount> {
    world
        .research_diffusion_discounts(viewer)
        .into_iter()
        .filter_map(|(tech, percent)| {
            Some(ResearchDiscount {
                tech: Tech::from_code(tech as u8)?,
                percent,
            })
        })
        .collect()
}
