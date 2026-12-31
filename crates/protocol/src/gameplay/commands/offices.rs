//! What a player orders his office holders to do.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RangerCommand {
    /// Walk the crew around a place to find what is there.
    Sweep { at: TileCoord },
    /// Stand the crew on posts around a place.
    Watch { at: TileCoord },
    /// Give the Ranger back to its own judgement.
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbbotCommand {
    /// Follow a Captain so the crew heals its army.
    AttachCaptain { captain: EntityId },
    /// Stand in the town at a place and fetch relics for its Monastery.
    AttachTown { at: TileCoord },
    /// Fetch relics around where the Abbot stands now.
    CollectRelics,
    /// Give the Abbot back to its own judgement.
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GovernorCommand {
    /// Resource mix (food, wood, gold, stone) for the province's Stewards.
    Focus { weights: [u8; 4] },
    /// Found a Town Center near a place.
    FoundTown { near: TileCoord },
    /// Train a Steward at the Town Center at a place.
    TrainSteward { at: TileCoord },
    /// Give the office back to its own judgement.
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CaptainCommand {
    /// Clear the route and destination with the army.
    Pacify { destination: WorldPosition },
    /// The Train button: buy recruits toward the army limit, or stop.
    SetTraining { enabled: bool },
    /// Unit-mix sliders, 0..=100 per role (infantry, archers, cavalry, siege, scouts).
    SetMix { mix: [u8; 5] },
}
