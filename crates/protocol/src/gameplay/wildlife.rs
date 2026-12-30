//! Bounded wildlife frames; a frame replaces the region's entire animal set.
use super::{ClientMessage, Error, economy};
use aoe_core::{EntityId, PlayerId, WorldPosition};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;

/// A decoding bound, far above what a view of the largest world holds; the
/// simulation has no animal limit. A full list stays under `MAX_MESSAGE`.
pub const MAX_ANIMALS: usize = 1 << 18;

pub use aoe_core::AnimalKind;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AnimalTask {
    Idle,
    Fleeing,
    Attacking,
    Dead,
    Carcass,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AnimalState {
    pub id: EntityId,
    pub kind: AnimalKind,
    pub owner: Option<PlayerId>,
    pub hp: u16,
    pub position: WorldPosition,
    pub task: AnimalTask,
    pub food_remaining: u16,
    pub target: Option<EntityId>,
    pub facing: u8,
    pub moving: bool,
    pub death_tick: Option<aoe_core::Tick>,
}

pub(super) fn valid_animal(a: &AnimalState) -> bool {
    let aoe_core::WildlifeRules { hp, food, .. } = *a.kind.rules();
    a.position.x >= 0
        && a.facing < 8
        && a.death_tick.is_none_or(|_| a.hp == 0)
        && (a.hp > 0 || !a.moving)
        && a.position.y >= 0
        && a.hp <= hp
        && a.food_remaining <= food
        && (a.owner.is_none() || a.kind.is_herdable())
        && if a.hp == 0 {
            matches!(a.task, AnimalTask::Dead | AnimalTask::Carcass) && a.target.is_none()
        } else {
            a.food_remaining == food
                && match a.task {
                    AnimalTask::Idle => a.target.is_none(),
                    AnimalTask::Fleeing => a.kind.is_prey() && a.target.is_none(),
                    AnimalTask::Attacking => {
                        a.kind.rules().attack != 0 && a.target.is_some_and(|id| id != a.id)
                    }
                    AnimalTask::Dead | AnimalTask::Carcass => false,
                }
        }
}
pub(super) fn validate_client(message: &ClientMessage) -> Result<(), Error> {
    if let ClientMessage::SetRallyOrder {
        target: super::RallyTarget::Ground(p),
        ..
    } = message
        && (p.x < 0 || p.y < 0)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::HuntOrder { unit_ids, .. } = message
        && (unit_ids.is_empty()
            || unit_ids.len() > economy::MAX_BUILD_GROUP
            || unit_ids.iter().collect::<BTreeSet<_>>().len() != unit_ids.len())
    {
        return Err(Error::InvalidEconomyState);
    }
    Ok(())
}
pub(super) fn bounded_animals<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<AnimalState>, D::Error> {
    economy::bounded::<D, _, MAX_ANIMALS>(d)
}
