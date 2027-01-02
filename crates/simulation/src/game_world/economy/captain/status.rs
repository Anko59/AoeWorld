//! Owner-visible bounded company offices, derived from authoritative membership.
use super::*;

pub use aoe_core::CompanyKind;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompanyStatus {
    pub leader: EntityId,
    pub kind: CompanyKind,
    pub size: u8,
    pub state: CaptainState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptainStatus {
    pub army_size: u16,
    pub state: CaptainState,
    pub training: bool,
    pub queued: u16,
    pub mix: [u8; 5],
    pub counts: [u16; 5],
    pub companies: [Option<CompanyStatus>; super::companies::COMPANIES],
    pub crossing: Option<aoe_core::Crossing>,
}

impl GameWorld {
    pub(super) fn captain_counts(&self, id: EntityId, army: &Army) -> [u16; 5] {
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
            // kind and count here while they occupy this Captain's places.
            for soldier in self.ranks.get(unit.id) {
                counts[r] += u16::from(self.captain_of(soldier.id) == Some(id));
            }
        }
        counts
    }

    pub fn captain_status(&self, id: EntityId) -> Option<CaptainStatus> {
        let army = self.economy.captains.armies.get(&id)?;
        let counts = self.captain_counts(id, army);
        let mut companies = [None; super::companies::COMPANIES];
        for (out, company) in companies.iter_mut().zip(&army.companies) {
            let &leader = company.members.first()?;
            let (fighting, moving) = company.members.iter().filter_map(|&id| self.unit(id)).fold(
                (false, false),
                |(fight, moving), u| {
                    (
                        fight || u.attack_target.is_some(),
                        moving || u.moving || u.planning,
                    )
                },
            );
            let state = if fighting {
                CaptainState::Fighting
            } else if moving {
                CaptainState::Marching
            } else {
                CaptainState::Idle
            };
            *out = Some(CompanyStatus {
                leader,
                kind: company.kind(),
                size: company.members.len() as u8,
                state,
            });
        }
        Some(CaptainStatus {
            army_size: army.members.len() as u16,
            state: army.state,
            training: army.training,
            queued: army.pending.len() as u16,
            mix: army.mix,
            counts,
            companies,
            crossing: army.crossing,
        })
    }

    pub(super) fn set_sergeant(&mut self, id: EntityId, enabled: bool) {
        if let Some(&index) = self.lookup.get(&id) {
            let unit = &mut self.units[index].state;
            if unit.sergeant != enabled {
                unit.sergeant = enabled;
                self.economy.captains.appearance_changes.insert(id);
            }
        }
    }
}

impl GameWorld {
    /// Restore the saved partition only after the normal role, ownership and
    /// capacity checks have reconstructed the membership (including files).
    pub(crate) fn restore_companies(&mut self, captain: EntityId, saved: &[Vec<EntityId>]) {
        let Some(army) = self.economy.captains.armies.get_mut(&captain) else {
            return;
        };
        if saved.is_empty() || saved.len() > army.members.len() {
            return;
        }
        let mut arms: BTreeMap<_, _> = army
            .companies
            .iter()
            .flat_map(|c| c.members.iter().map(move |&m| (m, c.arm)))
            .collect();
        let mut crews = 0;
        let mut restored = Vec::new();
        for members in saved {
            let Some(&leader) = members.first() else {
                return;
            };
            let Some(&arm) = arms.get(&leader) else {
                return;
            };
            if !members.is_sorted() || members.iter().any(|m| arms.remove(m) != Some(arm)) {
                return;
            }
            crews += usize::from(arm == companies::ENGINEERS);
            let c = companies::Company {
                arm,
                members: members.clone(),
                march: None,
                final_leg: false,
                order: None,
                formation: Default::default(),
                reform: false,
            };
            if members.len() > usize::from(c.kind().capacity()) {
                return;
            }
            restored.push(c);
        }
        if !arms.is_empty() || !CompanyKind::roster_fits(saved.len() - crews, crews) {
            return;
        }
        let old = std::mem::replace(&mut army.companies, restored);
        for c in old {
            self.set_sergeant(c.members[0], false);
        }
        for c in saved {
            self.set_sergeant(c[0], true);
        }
    }
}
