//! An Abbot's turn: tidy the crew, adopt idle monks, then walk the Abbot and give each idle
//! monk one order. Every order is one the player could give: move, pick up a relic, deposit.
use super::{
    ABBOT_CREW, ADOPT_TILES, AbbotGoal, KEEP_TILES, LEASH_TILES, PERIOD_SECONDS, RELIC_TILES,
    distance,
};
use crate::game_world::IdList;
use crate::{BuildingKind, GameUnit, GameWorld, TileVisibility, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};
use std::collections::BTreeSet;

/// How near a General the crew stands, so its healing reaches the army.
const FOLLOW_TILES: i32 = 3;

enum Act {
    Move(EntityId, TileCoord),
    Pickup(EntityId, EntityId),
    Deposit(EntityId, EntityId),
}

fn idle(unit: &GameUnit) -> bool {
    unit.hp > 0 && unit.task == UnitTask::Idle && !unit.moving && !unit.planning
}

impl GameWorld {
    /// The Abbots due this tick take their turns in id order.
    pub(in crate::game_world) fn advance_abbots(&mut self) {
        if self.economy.abbots.records.is_empty() {
            return;
        }
        let period = u64::from(self.config.tick_hz) * PERIOD_SECONDS;
        let now = self.tick.0;
        let due: Vec<EntityId> = self
            .economy
            .abbots
            .records
            .keys()
            .copied()
            .filter(|id| (now + u64::from(id.0)).is_multiple_of(period))
            .collect();
        for id in due {
            self.abbot_turn(id);
        }
    }

    pub(in crate::game_world) fn abbot_turn(&mut self, id: EntityId) {
        let Some(unit) = self.unit(id).filter(|u| u.hp > 0 && !self.embarked(id)) else {
            return;
        };
        let Some(record) = self.economy.abbots.records.get(&id) else {
            return;
        };
        let (player, mut goal, mut held, crew) = (
            record.player,
            record.goal,
            record.held_by_king,
            record.crew.clone(),
        );
        let here = unit.position.tile_floor();
        let mut work = 1u64;
        // A General that is gone ends the order: the Abbot goes back to its own judgement.
        if let Some(AbbotGoal::General(general)) = goal
            && self.attachable_general(player, general).is_none()
        {
            goal = None;
            held = false;
        }
        let mut crew = self.tidy_crew(id, player, here, crew);
        work += crew.len() as u64;
        let fresh = self.adoptable_monks(id, player, here, ABBOT_CREW.saturating_sub(crew.len()));
        work += fresh.len() as u64;
        for &monk in &fresh {
            crew.insert(monk);
            self.economy.abbots.crewed.insert(monk, id);
        }
        let target = match goal {
            Some(AbbotGoal::General(general)) => self
                .attachable_general(player, general)
                .map(|g| g.position.tile_floor()),
            Some(AbbotGoal::Town(tile)) => Some(tile),
            _ => None,
        };
        let keep = if matches!(goal, Some(AbbotGoal::General(_))) {
            FOLLOW_TILES
        } else {
            KEEP_TILES
        };
        let mut acts = Vec::new();
        if let Some(target) = target {
            let heading = self
                .movement_order(id)
                .map(|order| order.destination.tile_floor());
            let wandering = heading.is_some_and(|at| distance(at, target) > 2 * keep);
            if distance(here, target) > keep && (idle(&unit) || wandering) {
                acts.push(Act::Move(id, target));
            }
        }
        let settled = target.is_none_or(|at| distance(here, at) <= keep);
        let fetching = settled && !matches!(goal, Some(AbbotGoal::General(_)));
        let mut relics = Vec::new();
        let mut store = None;
        if fetching {
            relics = self.reachable_relics(player, here);
            store = self.relic_store(player, here);
            work += relics.len() as u64 + 1;
        }
        let mut taken = BTreeSet::new();
        let mut carrying = 0u8;
        for &monk in &crew {
            let Some(m) = self.unit(monk) else { continue };
            carrying += u8::from(m.holds_relic);
            if !idle(&m) {
                continue;
            }
            let at = m.position.tile_floor();
            let follow = |acts: &mut Vec<Act>| {
                if distance(at, here) > keep {
                    acts.push(Act::Move(monk, here));
                }
            };
            if !fetching {
                follow(&mut acts);
            } else if m.holds_relic {
                match store.filter(|&(_, tile)| self.monk_route(player, at, tile)) {
                    Some((building, _)) => acts.push(Act::Deposit(monk, building)),
                    None => follow(&mut acts),
                }
            } else if store.is_some()
                && let Some(&(relic, _)) = relics.iter().find(|&&(relic, tile)| {
                    !taken.contains(&relic)
                        && !self.relic_pickup_claimed(relic)
                        && self.monk_route(player, at, tile)
                })
            {
                taken.insert(relic);
                acts.push(Act::Pickup(monk, relic));
            } else {
                follow(&mut acts);
            }
        }
        self.economy.abbots.work += work;
        for act in acts {
            match act {
                Act::Move(unit, tile) => {
                    if let Ok(at) = WorldPosition::from_tile_center(tile) {
                        let _ = self.issue_task_move(unit, at);
                    }
                }
                Act::Pickup(monk, relic) => {
                    let _ = self.issue_pickup_relic(player, monk, relic);
                }
                Act::Deposit(monk, building) => {
                    let _ = self.issue_deposit_relic(player, monk, building);
                }
            }
        }
        let Some(record) = self.economy.abbots.records.get(&id) else {
            return;
        };
        let changed = record.crew != crew
            || record.goal != goal
            || record.held_by_king != held
            || record.carrying != carrying;
        if changed && let Some(record) = self.economy.abbots.records.get_mut(&id) {
            record.crew = crew;
            record.goal = goal;
            record.held_by_king = held;
            record.carrying = carrying;
        }
    }

    /// An own, living, free General on the map.
    pub(super) fn attachable_general(
        &self,
        player: PlayerId,
        general: EntityId,
    ) -> Option<GameUnit> {
        self.unit(general).filter(|u| {
            u.kind == UnitKind::General && u.player == player && u.hp > 0 && !self.embarked(u.id)
        })
    }

    /// The crew without the dead, the departed and the monks the player took away.
    fn tidy_crew(
        &mut self,
        abbot: EntityId,
        player: PlayerId,
        here: TileCoord,
        crew: IdList,
    ) -> IdList {
        let mut kept = IdList::new();
        for monk in crew {
            let stays = self.unit(monk).is_some_and(|u| {
                u.hp > 0
                    && u.kind == UnitKind::Monk
                    && u.player == player
                    && (u.holds_relic || distance(u.position.tile_floor(), here) <= LEASH_TILES)
            }) && self.abbot_of(monk) == Some(abbot);
            if stays {
                kept.insert(monk);
            } else if self.abbot_of(monk) == Some(abbot) {
                self.economy.abbots.crewed.remove(&monk);
            }
        }
        kept
    }

    /// The nearest idle monks of the player that no Abbot leads yet.
    fn adoptable_monks(
        &self,
        _abbot: EntityId,
        player: PlayerId,
        here: TileCoord,
        room: usize,
    ) -> Vec<EntityId> {
        if room == 0 {
            return Vec::new();
        }
        let rect = TileRect::from_xywh(
            here.x - ADOPT_TILES,
            here.y - ADOPT_TILES,
            2 * ADOPT_TILES + 1,
            2 * ADOPT_TILES + 1,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut found = Vec::new();
        self.visit_units_in_rect(rect, |u| {
            if u.kind == UnitKind::Monk
                && u.player == player
                && idle(u)
                && !u.holds_relic
                && !self.economy.abbots.crewed.contains_key(&u.id)
            {
                found.push((distance(u.position.tile_floor(), here), u.id));
            }
        });
        found.sort_unstable();
        found.into_iter().take(room).map(|(_, id)| id).collect()
    }

    /// Relics on the ground near `here` that the player sees and a monk can walk to, nearest first.
    fn reachable_relics(&self, player: PlayerId, here: TileCoord) -> Vec<(EntityId, TileCoord)> {
        let mut found: Vec<_> = self
            .ground_relics()
            .filter_map(|(id, position)| {
                let tile = position.tile_floor();
                let travel = distance(here, tile);
                (travel <= RELIC_TILES && self.visibility(player, tile) == TileVisibility::Visible)
                    .then_some((travel, id, tile))
            })
            .collect();
        found.sort_unstable();
        found
            .into_iter()
            .filter(|&(_, _, tile)| self.monk_route(player, here, tile))
            .map(|(_, id, tile)| (id, tile))
            .collect()
    }

    /// The nearest complete Monastery of the player with room for a relic, reachable on foot.
    fn relic_store(&self, player: PlayerId, here: TileCoord) -> Option<(EntityId, TileCoord)> {
        let mut stores: Vec<_> = self
            .player_buildings_of(player, BuildingKind::Monastery)
            .filter(|b| b.hp > 0 && b.is_complete() && self.monastery_has_relic_space(b.id))
            .filter_map(|b| {
                crate::game_world::economy::placement::perimeter(b.footprint)
                    .into_iter()
                    .map(|tile| (distance(here, tile), b.id, tile))
                    .min()
            })
            .collect();
        stores.sort_unstable();
        stores
            .into_iter()
            .find(|&(_, _, tile)| self.monk_route(player, here, tile))
            .map(|(_, id, tile)| (id, tile))
    }

    fn monk_route(&self, player: PlayerId, from: TileCoord, to: TileCoord) -> bool {
        !self.has_route_navigation()
            || aoe_map::LandBucket::for_radius(UnitKind::Monk.collision_radius()).is_none_or(
                |bucket| {
                    self.land_reachable(player, bucket, from, to)
                        .unwrap_or(false)
                },
            )
    }
}
