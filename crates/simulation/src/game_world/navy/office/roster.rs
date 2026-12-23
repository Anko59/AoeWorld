use super::*;
use crate::game_world::IdList;
use std::collections::VecDeque;

impl GameWorld {
    pub(super) fn seat_navy_fleet(
        &mut self,
        admiral: OfficeId,
        player: PlayerId,
        territory: Territory,
        selected: IdList,
        period: u64,
    ) {
        // The group belongs to the Dock. Changing a flagship keeps the other
        // Captains in their original group and leaves its seat available.
        let mut next_slot = 0;
        let mut free: VecDeque<_> = self
            .economy
            .offices
            .children(admiral)
            .filter_map(|group| {
                next_slot += 1;
                let members = self
                    .economy
                    .offices
                    .children(group)
                    .filter(|&id| {
                        self.office(id)
                            .is_some_and(|office| office.holder.is_some())
                    })
                    .count();
                let seats = FLOTILLA.saturating_sub(members);
                (seats > 0).then_some((group, seats))
            })
            .collect();
        for ship in selected {
            let captain = OfficeId::new(ship, OfficeRank::Captain);
            let prior = self.office(captain).and_then(|office| office.parent);
            let local = self
                .office(captain)
                .filter(|office| office.holder == Some(ship))
                .and_then(|office| office.parent)
                .filter(|&group| {
                    self.office(group)
                        .is_some_and(|office| office.parent == Some(admiral))
                });
            let commodore = if let Some(group) = local {
                group
            } else if let Some((group, seats)) = free.front_mut() {
                let group = *group;
                *seats -= 1;
                if *seats == 0 {
                    free.pop_front();
                }
                group
            } else {
                let group = loop {
                    let id = OfficeId::flotilla(admiral.anchor, player, next_slot);
                    next_slot += 1;
                    if self.office(id).is_none() {
                        break id;
                    }
                };
                let phase =
                    self.economy
                        .offices
                        .spread(OfficeRank::Commodore, period, u64::from(ship.0));
                self.economy.offices.found_on_phase(
                    group,
                    player,
                    territory,
                    Some(ship),
                    period,
                    phase,
                );
                self.economy.offices.link(admiral, group);
                free.push_back((group, FLOTILLA - 1));
                group
            };
            if let Some(old) = prior.filter(|&old| old != commodore)
                && self
                    .office(old)
                    .is_some_and(|office| office.holder == Some(ship))
            {
                self.economy.offices.vacate(old);
            }
            if self
                .office(commodore)
                .is_some_and(|office| office.holder.is_none())
            {
                self.economy.offices.appoint(commodore, ship);
            }
            self.release_navy_ferry(ship);
            self.economy
                .offices
                .found(captain, player, territory, Some(ship), 1);
            self.economy.offices.relocate(captain, territory);
            self.economy.offices.appoint(captain, ship);
            self.economy.offices.link(commodore, captain);
            self.economy.offices.clear_intent(captain);
        }
    }
}
