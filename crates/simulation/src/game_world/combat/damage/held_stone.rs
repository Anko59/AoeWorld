//! Stone splash of a held battle: a catapult's blows, folded by a round, hurt
//! what stands around the struck unit as `resolve_splash` (`castle/mod.rs`)
//! hurts it for a stone in flight. Positions are read when the round is
//! resolved, so the share of the opposing group a blow reaches follows how
//! densely it stands. One area per fold, only for fighters with such a weapon.
use super::{HitPower, Weapon};
use crate::GameWorld;
use crate::game_world::combat::siege::blast_hundredths;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, WorldPosition};
use std::collections::BTreeMap;

impl GameWorld {
    /// Whether the stock stone splash applies to blows of `power`: a
    /// Mangonel or Onager line weapon (a Trebuchet hits its aim point only).
    pub(super) fn held_stone_radius(power: &HitPower) -> Option<i64> {
        let Some(Weapon::Unit(kind, _)) = power.weapon else {
            return None;
        };
        let hundredths = blast_hundredths(kind);
        (kind.is_artillery() && hundredths > 0)
            .then(|| i64::from(FIXED_SUBUNITS_PER_TILE) * i64::from(hundredths) / 100)
    }

    /// The stone splash of `power`'s blows on `target`, centred on `centre`
    /// where the target stood. The inner half of the radius takes full
    /// damage and the rest half; allies take none.
    pub(super) fn held_stone_splash(
        &mut self,
        (attacker, player): (EntityId, PlayerId),
        target: EntityId,
        centre: WorldPosition,
        radius: i64,
        mut power: HitPower,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(Weapon::Unit(kind, _)) = power.weapon else {
            return;
        };
        let mut victims: BTreeMap<EntityId, i32> = BTreeMap::new();
        let bounds = self.splash_bounds(Some(target), centre, radius as i32);
        for unit in self.query(bounds).0 {
            let (origin, extra) = self.splash_hull(Some(target), centre, unit.kind);
            let dx = i64::from(unit.position.x) - i64::from(origin.x);
            let dy = i64::from(unit.position.y) - i64::from(origin.y);
            let d = dx * dx + dy * dy;
            if unit.id != target
                && unit.id != attacker
                && unit.hp > 0
                && !self.embarked(unit.id)
                && !self.allied_seats(player, unit.player)
                && d <= (radius + extra).pow(2)
            {
                let inner = if extra == 0 {
                    d <= radius * radius / 4
                } else {
                    d <= (radius / 2 + extra).pow(2)
                };
                victims.insert(unit.id, if inner { 100 } else { 50 });
            }
        }
        let tiles = self.splash_rect(centre, radius as i32);
        for y in (tiles.min.y - 1).max(0)..tiles.max.y {
            for x in (tiles.min.x - 1).max(0)..tiles.max.x {
                if let Some(id) = self.building_at(TileCoord::new(x, y))
                    && id != target
                    && !victims.contains_key(&id)
                    && let Some(building) = self.building(id)
                    && !self.allied_seats(player, building.player)
                    && crate::game_world::combat::tick::Goal::Building(building.footprint)
                        .distance_squared(centre)
                        <= radius * radius
                {
                    victims.insert(id, 100);
                }
            }
        }
        self.combat.held.splash_victims += victims.len() as u64;
        for (victim, share) in victims {
            power.bonus = self.unit_damage_bonus(kind, victim);
            power.area_hundredths = Some(share);
            self.resolve_damage((attacker, player), victim, power, changed);
        }
    }
}
