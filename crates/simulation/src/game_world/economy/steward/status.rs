//! Owner-visible explanation of what a Steward's domain is doing, derived
//! from the same facts the economy pass acts on. Telemetry only: it never
//! influences a decision, so it is not part of the canonical hash.

/// Why a domain is not growing, in the order the economy pass checks them.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StewardWait {
    /// Not yet evaluated, or training is under way.
    #[default]
    Growing,
    /// A budgeted residents/buildings census is still in progress. Production
    /// resumes after its retained scan reaches the end.
    Census,
    /// Residents plus queued villagers reached the 100-villager limit.
    Full,
    /// No complete Town Center lies inside this Steward's territory.
    NoTownCenter,
    /// The player's population cap is reached; a House is wanted.
    Population,
    /// Not enough food for the next villager.
    Food,
    /// Training is off for this Steward, or waits while villagers who already
    /// live here or next door have no work or no place.
    Paused,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StewardStatus {
    pub settings: super::StewardSettings,
    /// Villagers this Steward currently manages.
    pub managed: u16,
    /// Living villagers (including sheltered) inside its territory.
    pub residents: u16,
    pub wait: StewardWait,
}

impl crate::GameWorld {
    /// The switch its Governor should set for this Steward's villager training:
    /// on while its domain has a place and work for one more, off while it has
    /// none or a villager elsewhere in the province waits for one. `None` when
    /// it stands right already, or an AI realm sets it.
    pub(crate) fn steward_training_change(&self, id: aoe_core::EntityId) -> Option<bool> {
        let home = self.economy.steward_homes.get(&id)?;
        let train = !home.realm_office && self.steward_may_train(home.player, id);
        (!home.realm_office && home.settings.training != train).then_some(train)
    }
}
