//! Decide when a distant army needs to fight or shorten its next stride.
use super::super::{contact::Contact, group_ride::include_tile};
use super::*;

impl GameWorld {
    /// Whether an attack-moving company may meet an enemy within its next
    /// long stride: then it is updated at the ordinary column pace.
    pub(super) fn march_threatened(&self, carrier: usize, group: &Group) -> bool {
        if !group.attack_move {
            return false;
        }
        let at = group.anchor.tile_floor();
        let margin = self.column_contact_margin(group);
        let area =
            TileRect::from_xywh(at.x - margin, at.y - margin, 2 * margin + 1, 2 * margin + 1);
        self.contact_in(area, self.units[carrier].state.player)
            .is_some()
    }

    /// Before the unseen armies due this tick walk on, each attack-moving one
    /// looks once: enemy units within a clash fight it as one held battle, and
    /// members that see something else to strike peel off to it. Stragglers on
    /// a detour of their own rejoin the column.
    pub(super) fn march_looks(&mut self, changed: &mut Vec<EntityId>) {
        let leaders = self.formations.active.keys().copied().collect::<Vec<_>>();
        let looks = crate::game_world::parallel::par_map_each(&leaders, |leader| {
            let &index = self.lookup.get(leader)?;
            let group = self.formations.active.get(leader)?;
            // A plain move with everyone in line has no look or detour to
            // resolve. The decision pass checks column eligibility later.
            if !group.attack_move {
                if !group.members.iter().any(|m| m.detached) || !self.column_candidate(index, group)
                {
                    return None;
                }
                return Some((true, None));
            }
            let from = group.anchor.tile_floor();
            let mut bounds = TileRect::from_xywh(from.x, from.y, 1, 1);
            let mut detached = false;
            // Each body is already in hand while checking the watched area.
            if !self.can_march_together(index, group, |tile, off| {
                include_tile(&mut bounds, tile);
                detached |= off;
            }) {
                return None;
            }
            let margin = 10;
            let area = TileRect::from_xywh(
                bounds.min.x - margin,
                bounds.min.y - margin,
                bounds.width() + margin * 2,
                bounds.height() + margin * 2,
            );
            let player = self.units[index].state.player;
            let contact = match self.contact_in(area, player) {
                Some(Contact::Building) if !self.enemy_buildings_near(area, player) => None,
                contact => contact,
            };
            (detached || contact.is_some()).then_some((detached, contact))
        });
        let _acting = self.ride_span("columns_look_act");
        let mut lookouts = Vec::new();
        for (leader, look) in leaders.into_iter().zip(looks) {
            let Some((detached, contact)) = look else {
                continue;
            };
            if detached && let Some(mut group) = self.formations.active.remove(&leader) {
                self.reset_group_detours(&mut group);
                self.formations.active.insert(leader, group);
            }
            let Some(contact) = contact else {
                continue;
            };
            if contact == Contact::Unit {
                let members = self.attached_members(leader);
                if self.hold_group_clash(&members) {
                    continue;
                }
            }
            lookouts.push(leader);
        }
        self.look_on_march(&lookouts, changed);
    }
}
