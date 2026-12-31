//! Which enemy the soldiers can walk to, and what they do about one they cannot.
use super::super::*;
use crate::GameUnit;
use crate::game_world::economy::captain::distance;
use aoe_map::{LandBucket, RegionReachability};

type Raider = (EntityId, WorldPosition);

impl GameWorld {
    /// The enemy nearest the Castle that soldiers can walk to, and the nearest
    /// of all: one beyond water must not hide a raid on our own ground.
    pub(super) fn vassal_raiders(
        &self,
        player: PlayerId,
        castle: EntityId,
        center: TileCoord,
        units: &[GameUnit],
    ) -> (Option<Raider>, Option<Raider>) {
        // `units` holds only the domain's ground (see the visit). An ally or a
        // herd there is no raid.
        let raider = |u: &&GameUnit| {
            u.hp > 0
                && !self.is_deserter(u.id)
                && self.is_enemy(player, u.player)
                && self.unit_visible_to(player, u.id)
                && !self.spy_hidden(u.id)
        };
        let order = |u: &&GameUnit| {
            let at = u.position.tile_floor();
            (
                crate::game_world::economy::placement::distance_squared(at, center),
                u.id,
            )
        };
        let walks = |u: &GameUnit| {
            let tile = u.position.tile_floor();
            let muster = self.vassal_muster_point(player, castle, center, tile);
            self.vassal_can_walk(player, muster, u.id, u.position)
        };
        let Some(first) = units.iter().filter(raider).min_by_key(order) else {
            return (None, None);
        };
        let nearest = Some((first.id, first.position));
        if walks(first) {
            return (nearest, nearest);
        }
        // Only now look further, asking once for each tile.
        let mut others: Vec<&GameUnit> = units.iter().filter(raider).collect();
        others.sort_unstable_by_key(order);
        let spot = |u: &GameUnit| {
            let at = u.position.tile_floor();
            (at.x, at.y, u.kind.is_naval())
        };
        let mut cut_off = BTreeSet::from([spot(first)]);
        let walkable = others
            .into_iter()
            .find(|u| cut_off.insert(spot(u)) && walks(u))
            .map(|u| (u.id, u.position));
        (walkable, nearest)
    }

    /// No ship, and no land cut off from the gathering point. What the region
    /// layer cannot decide counts as reachable.
    pub(super) fn vassal_can_walk(
        &self,
        player: PlayerId,
        from: TileCoord,
        enemy: EntityId,
        at: WorldPosition,
    ) -> bool {
        if self.unit(enemy).is_some_and(|u| u.kind.is_naval()) {
            return false;
        }
        LandBucket::for_radius(UnitKind::Militia.collision_radius()).is_none_or(|bucket| {
            !matches!(
                self.land_reachable_bounded(player, bucket, from, at.tile_floor()),
                Ok(RegionReachability::Unreachable)
            )
        })
    }

    /// Nobody can walk to this one: whoever reaches him from here shoots, the
    /// rest wait at the point, and no group is left out on his account.
    pub(super) fn vassal_shoot_across(
        &mut self,
        id: EntityId,
        enemy: EntityId,
        muster: TileCoord,
        changed: &mut Vec<EntityId>,
    ) {
        self.finish_vassal_recall(id);
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        d.sortie.clear();
        d.sortie_to = None;
        let (player, center) = (d.player, d.center);
        let soldiers: Vec<_> = d.soldiers.iter().copied().collect();
        let Some(at) = self
            .unit(enemy)
            .map(|u| u.position)
            .or_else(|| self.building_tile(enemy))
        else {
            return;
        };
        for soldier in soldiers {
            let Some(u) = self.unit(soldier) else {
                continue;
            };
            changed.push(soldier);
            let range = i64::from(self.base_unit_stats(u.player, u.kind).range);
            if range > 1 && distance(u.position, at) <= (range * 1024).pow(2) {
                if u.attack_target != Some(enemy) {
                    self.record_vassal_decision();
                    let _ = self.issue_attack_in_combat_phase(player, soldier, enemy);
                }
            } else {
                self.hold_at_muster(soldier, center, muster, false);
            }
        }
    }

    pub(super) fn building_tile(&self, id: EntityId) -> Option<WorldPosition> {
        WorldPosition::from_tile_center(self.building(id)?.footprint.min).ok()
    }
}
