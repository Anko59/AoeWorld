//! What a held battle may hold: units, and buildings as targets (sieges).
use super::CONTACT_TILES;
use crate::GameWorld;
use crate::game_world::combat::tick::Goal;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, TileRect, WorldPosition};

/// Where a member stands and whose it is.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub(super) player: PlayerId,
    /// Its tile, or its footprint's centre tile.
    pub(super) at: TileCoord,
    pub(super) building: bool,
}

impl GameWorld {
    /// A living unit, or a building that can be damaged.
    pub(super) fn spot(&self, id: EntityId) -> Option<Spot> {
        if let Some(u) = self.unit(id) {
            return (u.hp > 0).then_some(Spot {
                player: u.player,
                at: u.position.tile_floor(),
                building: false,
            });
        }
        let b = self
            .building(id)
            .filter(|b| b.hp > 0 && !b.is_unstarted())?;
        Some(Spot {
            player: b.player,
            at: Goal::Building(b.footprint).centre().tile_floor(),
            building: true,
        })
    }

    /// Hit points left in quarters, for a blow that must not overkill.
    pub(super) fn quarters_left(&self, id: EntityId) -> u64 {
        let hp = self
            .unit(id)
            .map(|u| u.hp)
            .or_else(|| self.building(id).map(|b| b.hp))
            .unwrap_or(0);
        let quarter = self
            .combat
            .hp_quarters
            .get(id.0 as usize)
            .copied()
            .unwrap_or(0);
        u64::from(hp) * 4 + u64::from(quarter)
    }

    /// An attack is folded once it is a fight, not a chase: the target
    /// stands (a building, or a unit already held or without an order) and
    /// the attacker is within `CONTACT_TILES` of its reach. Folding
    /// approaches and chases stopped marchers again and again as they left
    /// and rejoined (#1519 game score).
    pub(super) fn in_contact(&self, id: EntityId, target: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let standing = self.combat.held.holds(target)
            || match self.lookup.get(&target) {
                Some(&victim) => {
                    let v = &self.units[victim];
                    v.order.is_none() && !v.state.moving && !v.state.planning
                }
                None => self.spot(target).is_some_and(|s| s.building),
            };
        let unit = &self.units[index].state;
        standing
            && self.attack_goal(target, unit.player).is_some_and(|goal| {
                let (_, range) =
                    self.native_attack_ranges(unit.player, &self.unit_state_stats(unit));
                let reach = range + i64::from(CONTACT_TILES * FIXED_SUBUNITS_PER_TILE);
                goal.distance_squared(unit.position) <= reach * reach
            })
    }

    /// Alive, not carried, not a human's, not watched; an attacker must
    /// strike with an ordinary blow (`held_weapon`).
    pub(super) fn holdable(&self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return self.building(id).is_some_and(|b| {
                b.hp > 0
                    && !b.is_unstarted()
                    && !self.vision.human_seats.contains(&b.player)
                    && !self.watched_rect(b.footprint)
            });
        };
        let unit = &self.units[index].state;
        unit.hp > 0
            && !self.vision.human_seats.contains(&unit.player)
            && !self.embarked(id)
            && !self.watched_tile(unit.position.tile_floor())
            && self.combat.attackers.get(&id).is_none_or(|a| {
                plain_weapon(unit.kind) || (unit.kind.is_ram() && self.building(a.target).is_some())
            })
    }

    /// The member of `among` hostile to `player` that it would strike next:
    /// the nearest unit, else the nearest building. A ram strikes buildings
    /// only.
    pub(super) fn nearest_enemy(
        &self,
        player: PlayerId,
        at: WorldPosition,
        among: &[EntityId],
        ram: bool,
    ) -> Option<EntityId> {
        let tile = at.tile_floor();
        among
            .iter()
            .filter_map(|&id| Some((id, self.spot(id)?)))
            .filter(|(_, s)| self.is_enemy(player, s.player) && (!ram || s.building))
            .min_by_key(|&(id, s)| {
                let near = match self.unit(id) {
                    Some(u) => {
                        let (dx, dy) = (
                            i64::from(u.position.x - at.x),
                            i64::from(u.position.y - at.y),
                        );
                        dx * dx + dy * dy
                    }
                    None => {
                        let d = TileRect::from_xywh(s.at.x, s.at.y, 1, 1);
                        let (dx, dy) = (i64::from(d.min.x - tile.x), i64::from(d.min.y - tile.y));
                        (dx * dx + dy * dy) * i64::from(FIXED_SUBUNITS_PER_TILE).pow(2)
                    }
                };
                (s.building, near, id)
            })
            .map(|(id, _)| id)
    }
}

/// Units whose blow is one ordinary hit: no conversion, explosion, splash,
/// packing or siege weapon.
pub(super) fn plain_weapon(kind: crate::UnitKind) -> bool {
    use crate::UnitKind as K;
    !(matches!(kind, K::Monk | K::Petard)
        || kind.is_demolition()
        || kind.is_siege()
        || kind.is_artillery()
        || kind.is_trebuchet()
        || kind.is_cannon_ship())
}
