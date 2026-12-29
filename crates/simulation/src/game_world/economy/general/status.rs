//! Owner-visible bounded squad offices, derived from authoritative membership.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SquadKind {
    Infantry,
    Archers,
    Cavalry,
    Siege,
    Engineers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SquadStatus {
    pub leader: EntityId,
    pub kind: SquadKind,
    pub size: u8,
    pub state: GeneralState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneralStatus {
    pub army_size: u16,
    pub state: GeneralState,
    pub training: bool,
    pub queued: u16,
    pub mix: [u8; 5],
    pub counts: [u16; 5],
    pub squads: [Option<SquadStatus>; super::squads::SQUADS],
    pub crossing: Option<aoe_core::Crossing>,
}

impl GameWorld {
    pub(super) fn general_counts(&self, id: EntityId, army: &Army) -> [u16; 5] {
        let mut counts = [0; 5];
        for unit in army
            .members
            .iter()
            .filter_map(|&m| self.unit(m).filter(|u| u.hp > 0))
        {
            let Some(r) = self.soldier_role(unit.player, unit.kind) else {
                continue;
            };
            counts[r] += 1;
            // Only the head has a position. Its followers have the same
            // kind and count here while they occupy this General's places.
            for soldier in self.ranks.get(unit.id) {
                counts[r] += u16::from(self.general_controller(soldier.id) == Some(id));
            }
        }
        counts
    }

    pub fn general_status(&self, id: EntityId) -> Option<GeneralStatus> {
        let army = self.economy.generals.armies.get(&id)?;
        let counts = self.general_counts(id, army);
        let mut squads = [None; super::squads::SQUADS];
        for (out, squad) in squads.iter_mut().zip(&army.squads) {
            let &leader = squad.members.first()?;
            let (fighting, moving) = squad.members.iter().filter_map(|&id| self.unit(id)).fold(
                (false, false),
                |(fight, moving), u| {
                    (
                        fight || u.attack_target.is_some(),
                        moving || u.moving || u.planning,
                    )
                },
            );
            let state = if fighting {
                GeneralState::Fighting
            } else if moving && army.state == GeneralState::Retreating {
                GeneralState::Retreating
            } else if moving {
                GeneralState::Marching
            } else {
                GeneralState::Idle
            };
            *out = Some(SquadStatus {
                leader,
                kind: [
                    SquadKind::Infantry,
                    SquadKind::Archers,
                    SquadKind::Cavalry,
                    SquadKind::Siege,
                    SquadKind::Engineers,
                ][squad.arm],
                size: squad.members.len() as u8,
                state,
            });
        }
        Some(GeneralStatus {
            army_size: army.members.len() as u16,
            state: army.state,
            training: army.training,
            queued: army.pending.len() as u16,
            mix: army.mix,
            counts,
            squads,
            crossing: army.crossing,
        })
    }

    pub(super) fn set_sergeant(&mut self, id: EntityId, enabled: bool) {
        if let Some(&index) = self.lookup.get(&id) {
            let unit = &mut self.units[index].state;
            if unit.sergeant != enabled {
                unit.sergeant = enabled;
                self.economy.generals.appearance_changes.insert(id);
            }
        }
    }
}
