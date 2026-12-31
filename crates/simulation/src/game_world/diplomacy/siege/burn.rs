//! A seat below a quarter health that nobody looks after burns down.
use super::*;

/// Seconds a seat at a quarter health takes to burn to the ground, about.
const BURN_SECONDS: u16 = 180;

impl GameWorld {
    /// One second of fire for a seat with no officer, no soldier of its owner
    /// and no repair since the last look. A realm's last seat never burns.
    pub(super) fn burn_seat(&mut self, id: EntityId, defended: bool, changed: &mut Vec<EntityId>) {
        let Some(site) = self.economy.buildings.get(&id) else {
            return;
        };
        let (owner, hp, max_hp) = (site.player, site.hp, site.max_hp);
        let idle = below_quarter(hp, max_hp)
            && !defended
            && !officer_inside(site)
            && self.has_other_seat(owner, id);
        let Some(siege) = self.diplomacy.conquests.sieges.get_mut(&id) else {
            return;
        };
        // Health gained since the last look is a repair under way.
        let repaired = hp > siege.seen;
        siege.seen = hp;
        if !idle || repaired || siege.progress > 0 {
            return;
        }
        let left = hp.saturating_sub((max_hp / 4).div_ceil(BURN_SECONDS).max(1));
        siege.seen = left;
        if left > 0 {
            if let Some(site) = self.building_mut(id) {
                site.hp = left;
            }
            return;
        }
        self.burn_down(id, changed);
    }

    fn burn_down(&mut self, id: EntityId, changed: &mut Vec<EntityId>) {
        let Some(site) = self.economy.buildings.get(&id) else {
            return;
        };
        let (owner, kind, at) = (site.player, site.kind, site.footprint.min);
        let inside: Vec<_> = site.garrison.iter().map(|g| g.unit.id).collect();
        // Those inside are back on the map: the tick reports them.
        changed.extend(inside);
        self.diplomacy.conquests.sieges.remove(&id);
        self.destroy_building(id);
        self.diplomacy.seats_razed += 1;
        if kind == BuildingKind::TownCenter {
            self.alert_town_lost(id, owner, at, false);
        }
    }
}
