//! Goals rulers can give the settlement, church and intelligence offices.
use crate::TileCoord;
use serde::{Deserialize, Serialize};

/// Address the realm office or an established branch from its headquarters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum CivicReceiver {
    #[default]
    Realm,
    Region(TileCoord),
    Local(TileCoord),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CivicGoal {
    Settle,
    Annex,
    Develop,
    Monastery,
    Heal,
    Convert,
    Relics,
    Scout,
    Watch,
    Watchtower,
    Balance,
}

impl CivicGoal {
    /// Order form indices, in track order.
    pub const ALL: [Self; 11] = [
        Self::Settle,
        Self::Annex,
        Self::Develop,
        Self::Monastery,
        Self::Heal,
        Self::Convert,
        Self::Relics,
        Self::Scout,
        Self::Watch,
        Self::Watchtower,
        Self::Balance,
    ];
}
