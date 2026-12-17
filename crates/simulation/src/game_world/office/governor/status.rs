//! The card of a seated Governor as its garrison entry carries it to the wire.
use super::*;

/// What the owner sees of a seated Governor, kept on its garrison entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GovernorStatus {
    pub province: u64,
    pub stewards: u8,
    pub vassals: u8,
    pub held_by_king: bool,
    pub intent: Option<(GovernorGoal, TileCoord)>,
    pub capacity: u8,
    pub towns: [Option<EntityId>; GOVERNOR_TOWNS],
    pub castle: Option<EntityId>,
    pub income: [u32; 4],
}

impl GameWorld {
    /// Writes the Governor's card onto its garrison entry for the wire.
    pub(in crate::game_world) fn refresh_governor_status(&mut self, unit: EntityId) {
        let Some(card) = self.governor_card(unit) else {
            return;
        };
        let status = GovernorStatus {
            province: card.province,
            stewards: card.stewards,
            vassals: card.vassals,
            held_by_king: card.held_by_king,
            capacity: card.capacity,
            towns: card.towns,
            castle: card.castle,
            income: card.income,
            intent: card.intent.and_then(|intent| match intent.goal {
                Goal::Governor(goal) => Some((goal, intent.at)),
                _ => None,
            }),
        };
        let Some(building) = card.building else {
            return;
        };
        if let Some(entry) = self
            .building_mut(building)
            .and_then(|b| b.garrison.iter_mut().find(|g| g.unit.id == unit))
        {
            entry.governor = Some(status);
        }
    }

    pub(super) fn set_steward_weights(
        &mut self,
        player: PlayerId,
        steward: EntityId,
        weights: [u8; 4],
    ) {
        if let Some(settings) = self.steward_settings(steward) {
            let _ = self.issue_steward_settings(
                player,
                steward,
                StewardSettings {
                    weights,
                    ..settings
                },
            );
        }
    }
}

pub(super) fn distance(a: TileCoord, b: TileCoord) -> i32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}
