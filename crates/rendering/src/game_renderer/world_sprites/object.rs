use super::{GameFrame, SceneResource, SceneUnit};

#[derive(Clone, Copy)]
pub(super) enum WorldObject {
    Resource(SceneResource, GameFrame, Option<GameFrame>),
    Unit(SceneUnit),
}

impl WorldObject {
    pub(super) fn position(self) -> [f64; 2] {
        match self {
            Self::Resource(resource, _, _) => resource.position,
            Self::Unit(unit) => unit.position,
        }
    }

    pub(super) fn stable_id(self) -> u64 {
        match self {
            Self::Resource(resource, _, _) => resource.id,
            Self::Unit(unit) => u64::from(unit.id.0),
        }
    }

    pub(super) fn elevation_meters(self) -> f64 {
        match self {
            Self::Resource(resource, _, _) => resource.elevation_meters,
            Self::Unit(unit) => f64::from(unit.elevation_meters),
        }
    }
}
