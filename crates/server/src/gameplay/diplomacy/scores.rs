use super::Slot;
use aoe_core::{DiplomaticStance, PlayerId};
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

pub(in crate::gameplay) struct Scores {
    pub(super) points: BTreeMap<PlayerId, [u32; 4]>,
    pub(super) teams: BTreeMap<PlayerId, PlayerId>,
}

impl Scores {
    pub(in crate::gameplay) fn new(world: &GameWorld, slots: &[Slot]) -> Self {
        let players = slots.iter().map(|slot| slot.player);
        let points = world.player_scores(players.clone());
        let mut teams: BTreeMap<_, _> = players.map(|player| (player, player)).collect();
        for &player in points
            .keys()
            .filter(|&&id| world.surrendered_to(id).is_none())
        {
            for (other, stance) in world.diplomatic_overrides(player) {
                if player < other
                    && stance == DiplomaticStance::Ally
                    && teams.contains_key(&other)
                    && world.surrendered_to(other).is_none()
                {
                    let left = root(&mut teams, player);
                    let right = root(&mut teams, other);
                    teams.insert(left.max(right), left.min(right));
                }
            }
        }
        for &player in points.keys() {
            let team = root(&mut teams, player);
            teams.insert(player, team);
        }
        Self { points, teams }
    }
}

fn root(teams: &mut BTreeMap<PlayerId, PlayerId>, mut player: PlayerId) -> PlayerId {
    while teams[&player] != player {
        let parent = teams[&player];
        teams.insert(player, teams[&parent]);
        player = teams[&player];
    }
    player
}
