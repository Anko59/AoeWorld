//! Look through successive rivers before committing the first span. A short
//! crossing can leave the army a long walk from the next usable bank.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

// One survey on reaching a bank, never a search per soldier. A distant or
// unexplored destination can exceed this window. In that case the frontier
// survey supplies the next leg, and the next bank gets a fresh look.
const SURVEY_TILES: usize = 4096;

/// Octile distance in tenths of a tile. The same scale applies on a deck.
fn walk(a: TileCoord, b: TileCoord) -> i64 {
    let x = i64::from(a.x.abs_diff(b.x));
    let y = i64::from(a.y.abs_diff(b.y));
    10 * x.max(y) + 4 * x.min(y)
}

impl GameWorld {
    /// A known stretch of water on the direct approach can warrant a
    /// shortcut. Reuse an existing local bridge before spending again.
    pub(in crate::game_world) fn water_ahead(
        &self,
        player: PlayerId,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        let Terrain::Map { generator, .. } = &self.terrain else {
            return false;
        };
        // A march can be much longer than a bridge preview. Sample
        // from the commander outwards, including on a westward march.
        let steps = i64::from(apart(from, to)).max(1);
        let mut line = (0..=steps.min(SURVEY_TILES as i64)).map(|i| {
            let at = |a: i32, b: i32| {
                let delta = i64::from(b - a);
                a + ((delta * i + delta.signum() * (steps / 2)) / steps) as i32
            };
            TileCoord::new(at(from.x, to.x), at(from.y, to.y))
        });
        let Some(water) = line.find(|&tile| {
            self.visibility(player, tile) != crate::TileVisibility::Unexplored
                && generator
                    .water_at_with_cancel(tile, &|| false)
                    .ok()
                    .flatten()
                    .is_some_and(|w| w != WaterKind::None)
        }) else {
            return false;
        };
        !self
            .player_buildings_of(player, BuildingKind::Bridge)
            .any(|b| {
                b.is_complete()
                    && b.bridge_span.is_some_and(|s| {
                        apart(s.from, water).min(apart(s.to, water)) <= SEARCH_TILES
                    })
            })
    }

    pub(in crate::game_world::economy::captain) fn march_bank(
        &mut self,
        captain: GameUnit,
        goal: WorldPosition,
    ) -> Option<WorldPosition> {
        if !self.has_route_navigation() {
            return None;
        }
        let bucket = aoe_map::LandBucket::for_radius(captain.kind.collision_radius())?;
        let from = self
            .route_origin(captain.kind, captain.position)
            .tile_floor();
        let to = goal.tile_floor();
        let connected = self.land_reachable(captain.player, bucket, from, to).ok()?;
        let army = &self.economy.captains.armies[&captain.id];
        if army.crossing == Some(Crossing::Laying) {
            return Some(captain.position);
        }
        let paid = army
            .bridge
            .and_then(|id| self.building(id))
            .filter(|b| !b.is_complete() && b.player == captain.player)
            .and_then(|b| b.bridge_span)
            .and_then(|span| {
                [(span.from, span.to), (span.to, span.from)]
                    .into_iter()
                    .find(|&(bank, far)| {
                        !connected
                            && self.land_reachable(captain.player, bucket, from, bank) == Ok(true)
                            && (self.land_reachable(captain.player, bucket, far, to) == Ok(true)
                                || apart(far, to) < apart(bank, to))
                    })
            });
        if connected
            && (!self.economy.captains.armies[&captain.id]
                .members
                .iter()
                .any(|&id| {
                    !self.economy.builders.contains_key(&id)
                        && self.unit(id).is_some_and(|u| u.kind == UnitKind::Engineer)
                })
                || !self.water_ahead(captain.player, from, to))
        {
            return None;
        }
        let bank = if let Some((bank, _)) = paid {
            bank
        } else if connected {
            self.shortcut_span(captain.player, from, to)?.0
        } else if let Site::At(bank, _) = self.crossing_site(captain.player, bucket, from, to) {
            bank
        } else {
            return None;
        };
        // Leave the bank itself clear for the foundation.
        let bank = WorldPosition::from_tile_center(bank).ok()?;
        let stand = crate::game_world::formation::group_step(bank, captain.position, 4 * 1024);
        Some(
            if self.land_reachable(captain.player, bucket, from, stand.tile_floor()) == Ok(true) {
                stand
            } else {
                bank
            },
        )
    }

    /// A* on walking steps and legal bank-to-bank edges. Minimise the whole
    /// walk, then the amount of new deck. Only the first bridge is ordered:
    /// the world can change while it is under construction.
    pub(in crate::game_world) fn first_span(
        &mut self,
        player: PlayerId,
        from: TileCoord,
        goal: TileCoord,
    ) -> Option<(TileCoord, TileCoord)> {
        self.survey_span(player, from, goal, false)
    }

    pub(super) fn shortcut_span(
        &mut self,
        player: PlayerId,
        from: TileCoord,
        goal: TileCoord,
    ) -> Option<(TileCoord, TileCoord)> {
        let (bank, far) = self.survey_span(player, from, goal, true)?;
        self.check_buildable(player, BuildingKind::Bridge, (apart(bank, far) - 1) as u32)
            .ok()?;
        Some((bank, far))
    }

    fn survey_span(
        &mut self,
        player: PlayerId,
        from: TileCoord,
        goal: TileCoord,
        optional: bool,
    ) -> Option<(TileCoord, TileCoord)> {
        let limit = self.economy.captains.survey_work + PASS_WORK;
        let mut best = BTreeMap::from([(from, (0_i64, 0_i64))]);
        let mut queue = BinaryHeap::from([Reverse((walk(from, goal), 0_i64, 0_i64, from, None))]);
        for _ in 0..SURVEY_TILES {
            let Reverse((_, built, cost, at, first)) = queue.pop()?;
            if best.get(&at) != Some(&(cost, built)) {
                continue;
            }
            if at == goal {
                return first;
            }
            let mut edges = Vec::new();
            for (dx, dy) in DIRECTIONS {
                let step = TileCoord::new(at.x + dx, at.y + dy);
                if self.tile_on_map(step)
                    && self.route_tile_admitted(player, step)
                    && self
                        .unit_step_clear(UnitKind::Captain, at, step)
                        .unwrap_or(false)
                {
                    edges.push((step, built, first));
                }
            }
            for far in self.far_banks(at, limit).1 {
                if self.economy.captains.survey_work >= limit {
                    return None;
                }
                if self.known_bridge_site(player, at, far) {
                    edges.push((
                        far,
                        built + i64::from(apart(at, far) - 1),
                        first.or(Some((at, far))),
                    ));
                }
            }
            if self.economy.captains.survey_work >= limit {
                return None;
            }
            for (next, deck, span) in edges {
                // An optional foundation must save five walking tiles
                // for setup plus one per paid deck tile. Mandatory spans
                // still minimise the complete walk across successive rivers.
                let setup = if optional && deck > built {
                    50 + 10 * (deck - built)
                } else {
                    0
                };
                let distance = cost + walk(at, next) + setup;
                if best.get(&next).is_some_and(|&old| old <= (distance, deck)) {
                    continue;
                }
                best.insert(next, (distance, deck));
                queue.push(Reverse((
                    distance + walk(next, goal),
                    deck,
                    distance,
                    next,
                    span,
                )));
            }
        }
        None
    }
}
