//! Impact-indexed encounters. Local membership is resolved from the existing
//! spatial index only when a viewer asks for their selected fight.
use super::{army, recent::Recent};
use crate::{GameUnit, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

const RADIUS: i32 = 24;
// A bucket's diagonal is shorter than the radius. At most one active centre
// fits per bucket, and finding a centre touches a fixed set of buckets.
const BUCKET: i32 = 16;

fn bucket(at: TileCoord) -> TileCoord {
    TileCoord::new(at.x.div_euclid(BUCKET), at.y.div_euclid(BUCKET))
}

fn near(a: TileCoord, b: TileCoord) -> bool {
    let dx = i64::from(a.x) - i64::from(b.x);
    let dy = i64::from(a.y) - i64::from(b.y);
    dx.abs() <= i64::from(RADIUS)
        && dy.abs() <= i64::from(RADIUS)
        && dx * dx + dy * dy <= i64::from(RADIUS * RADIUS)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BattleSide {
    pub committed: u64,
    pub hp: u64,
    pub max_hp: u64,
    pub lost: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BattleStatistics {
    pub at: [i32; 2],
    pub own: BattleSide,
    pub enemy: BattleSide,
}

#[derive(Debug)]
struct Region {
    centre: TileCoord,
    own: BattleSide,
    enemy: BattleSide,
    civilians: HashSet<EntityId>,
    incoming_alerts: [Option<u64>; 2],
}

#[derive(Debug, Default)]
struct Regions {
    spatial: Recent<TileCoord, Region>,
    generals: Recent<EntityId, TileCoord>,
}

impl Regions {
    fn at(&self, position: TileCoord, now: u64) -> Option<TileCoord> {
        let local = bucket(position);
        if self.spatial.get(local, now).is_some() {
            return Some(local);
        }
        let min = bucket(TileCoord::new(position.x - RADIUS, position.y - RADIUS));
        let max = bucket(TileCoord::new(position.x + RADIUS, position.y + RADIUS));
        let mut found = None;
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let key = TileCoord::new(x, y);
                if let Some((region, last)) = self.spatial.get(key, now)
                    && near(position, region.centre)
                    && found.is_none_or(|(previous, _)| last > previous)
                {
                    found = Some((last, key));
                }
            }
        }
        found.map(|(_, key)| key)
    }

    fn impact(&mut self, at: TileCoord, now: u64) -> &mut Region {
        let key = self.at(at, now).unwrap_or_else(|| bucket(at));
        self.spatial.touch(key, now, || Region {
            centre: at,
            own: BattleSide::default(),
            enemy: BattleSide::default(),
            civilians: HashSet::new(),
            incoming_alerts: [None; 2],
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Battles {
    viewers: HashMap<PlayerId, Regions>,
}

/// A resolved hit on a realm's unit or structure. The maximum HP belongs to
/// the victim at impact, so an upgrade or transfer cannot reprice old losses.
pub(crate) struct BattleImpact {
    pub source: (EntityId, PlayerId),
    pub victim: (EntityId, PlayerId),
    pub at: TileCoord,
    pub lost: Option<(UnitKind, u16)>,
    pub site: bool,
}

impl GameWorld {
    pub(crate) fn record_battle_impact(&mut self, impact: BattleImpact) {
        let (attacker, from) = impact.source;
        let (target, to) = impact.victim;
        if from == to {
            return;
        }
        let now = self.statistics_tick();
        let civilian = |id| {
            let index = *self.lookup.get(&id)?;
            let unit = &self.units[index].state;
            (unit.hp > 0 && army::class(unit.kind).is_none()).then_some(id)
        };
        let source_civilian = civilian(attacker);
        let target_civilian = civilian(target);
        // A realm always knows about a hit on one of its entities. Outgoing
        // hits on hidden targets do not establish or extend a reportable fight.
        if self.unit_visible_to(from, target) || self.building_entity_visible_to(from, target) {
            self.battle_view_impact(
                from,
                attacker,
                now,
                &impact,
                [source_civilian, target_civilian],
            );
        }
        let observed_source = source_civilian.filter(|&id| self.unit_visible_to(to, id));
        self.battle_view_impact(to, target, now, &impact, [observed_source, target_civilian]);
    }

    fn battle_view_impact(
        &mut self,
        viewer: PlayerId,
        owned: EntityId,
        now: u64,
        impact: &BattleImpact,
        civilians: [Option<EntityId>; 2],
    ) {
        let general = self.general_controller(owned);
        let own_loss = viewer == impact.victim.1;
        let lost = impact.lost.map(|(kind, hp)| {
            let cost = if own_loss {
                own_value(self, viewer, kind)
            } else {
                enemy_value(kind)
            };
            (cost, hp)
        });
        let regions = self.combat.battles.viewers.entry(viewer).or_default();
        let region = regions.impact(impact.at, now);
        region.civilians.extend(civilians.into_iter().flatten());
        if let Some((cost, hp)) = lost {
            let side = if own_loss {
                &mut region.own
            } else {
                &mut region.enemy
            };
            side.lost += cost;
            side.max_hp += 4 * u64::from(hp);
        }
        let next_alert = u64::from(aoe_core::REFERENCE_HZ) * 30;
        let last = &mut region.incoming_alerts[usize::from(impact.site)];
        if own_loss && last.is_none_or(|last| now.saturating_sub(last) >= next_alert) {
            *last = Some(now);
            self.economy
                .offices
                .feed_attack(viewer, self.tick.0, impact.at, impact.site);
        }
        let centre = region.centre;
        if let Some(general) = general {
            *regions.generals.touch(general, now, || centre) = centre;
        }
    }

    /// The most recent selected fight followed by the alert's fight, if distinct.
    pub fn battle_statistics(
        &self,
        viewer: PlayerId,
        selection: &[EntityId],
        alert: Option<TileCoord>,
    ) -> Vec<BattleStatistics> {
        let Some(regions) = self.combat.battles.viewers.get(&viewer) else {
            return Vec::new();
        };
        let now = self.statistics_tick();
        let selected = selection
            .iter()
            .filter_map(|&id| {
                let at = self
                    .unit(id)
                    .filter(|u| u.player == viewer && u.hp > 0)
                    .map(|u| u.position.tile_floor())
                    .or_else(|| {
                        self.building(id)
                            .filter(|b| b.player == viewer && b.hp > 0)
                            .map(|b| b.footprint.min)
                    })?;
                let led = regions
                    .generals
                    .get(id, now)
                    .and_then(|(at, _)| regions.at(*at, now));
                led.or_else(|| regions.at(at, now))
            })
            .max_by_key(|key| regions.spatial.get(*key, now).map(|(_, last)| last));
        let alert = alert
            .and_then(|at| regions.at(at, now))
            .filter(|key| Some(*key) != selected);
        selected
            .into_iter()
            .chain(alert)
            .filter_map(|key| regions.spatial.get(key, now))
            .map(|(region, _)| self.battle_row(viewer, region))
            .collect()
    }

    fn battle_row(&self, viewer: PlayerId, region: &Region) -> BattleStatistics {
        let TileCoord { x, y } = region.centre;
        let mut row = BattleStatistics {
            at: [x, y],
            own: region.own,
            enemy: region.enemy,
        };
        row.own.committed = row.own.lost;
        row.enemy.committed = row.enemy.lost;
        let left = (x - RADIUS).max(0);
        let top = (y - RADIUS).max(0);
        let right = (x + RADIUS + 1).min(self.config.width_tiles);
        let bottom = (y + RADIUS + 1).min(self.config.height_tiles);
        let rect = TileRect::from_xywh(left, top, right - left, bottom - top);
        self.visit_units_in_rect(rect, |unit| {
            let recently_hit = unit.last_hit.is_some_and(|hit| {
                self.tick.0.saturating_sub(hit.tick.0) < 30 * u64::from(self.config.tick_hz)
            });
            if near(region.centre, unit.position.tile_floor())
                && (army::class(unit.kind).is_some()
                    || recently_hit
                    || unit.attack_target.is_some()
                    || region.civilians.contains(&unit.id))
            {
                self.add_battle_unit(viewer, unit, &mut row);
            }
        });
        row
    }

    fn add_battle_unit(&self, viewer: PlayerId, unit: &GameUnit, row: &mut BattleStatistics) {
        if unit.hp == 0 {
            return;
        }
        let (side, cost) = if unit.player == viewer {
            (&mut row.own, own_value(self, viewer, unit.kind))
        } else if !self.allied_seats(viewer, unit.player) && self.unit_visible_to(viewer, unit.id) {
            (&mut row.enemy, enemy_value(unit.kind))
        } else {
            return;
        };
        side.committed += cost;
        side.hp += u64::from(unit.hp) * 4 + u64::from(self.combat.hp_quarters[unit.id.0 as usize]);
        side.max_hp += u64::from(unit.max_hp) * 4;
    }
}

fn own_value(world: &GameWorld, owner: PlayerId, kind: UnitKind) -> u64 {
    value(world.player_unit_training(owner, kind))
}

fn enemy_value(kind: UnitKind) -> u64 {
    // Use standard prices so hidden rules and technology stay private. Town
    // Centers price Villagers outside the combat training table.
    if kind == UnitKind::Villager {
        return u64::from(crate::VILLAGE_RULES.villager_food_cost);
    }
    value(GameWorld::unit_training(kind))
}

fn value(training: Option<crate::UnitTraining>) -> u64 {
    training.map_or(0, |t| {
        [t.cost.food, t.cost.wood, t.cost.gold, t.cost.stone]
            .into_iter()
            .map(u64::from)
            .sum()
    })
}
