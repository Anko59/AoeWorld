use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Size {
    /// At the end of the window.
    pub units: u64,
    pub castle_unique_units: u64,
    pub buildings: u64,
    pub visible_tiles: u64,
    pub villagers: u64,
    pub idle_villagers: u64,
    /// Share of villagers standing idle, in parts per thousand, over the
    /// samples of the window.
    pub idle_villagers_permille: u64,
    /// Units in a province a person watches (#1370 B1), simulated in detail,
    /// and the others, which office mode would simulate as groups (B2).
    #[serde(default)]
    pub units_in_detail: u64,
    #[serde(default)]
    pub units_as_groups: u64,
    /// Units and buildings whose id showed for the first time in the window.
    pub units_produced: u64,
    pub buildings_produced: u64,
    /// Technologies completed during the window, including age advances.
    pub technologies_researched: u64,
    /// Age advances completed during the window (Feudal, Castle, Imperial), every seat.
    #[serde(default)]
    pub ages_advanced: u64,
    /// Defences brought to full health by a Works crew.
    pub works_defences_repaired: u64,
    /// Soldiers and commanders landed by a Navy office ferry.
    pub navy_passengers_landed: u64,
    /// Unclaimed tiles enclosed by an owned Vassal forest at the end of the window.
    #[serde(default)]
    pub vassal_forest_clearing_tiles: u64,
    /// Tree tiles opened by harvesting during the window.
    #[serde(default)]
    pub trees_felled: u64,
    #[serde(default)]
    pub expansion_towns: u64,
    #[serde(default)]
    pub church_relics: u64,
    #[serde(default)]
    pub church_chaplains: u64,
    #[serde(default)]
    pub intelligence_watches: u64,
    #[serde(default)]
    pub intelligence_contacts: u64,
}
