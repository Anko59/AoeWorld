//! Main roads: one road network joins the towns of a player (#1642).
//!
//! The towns are the finished Town Centers. One at a time, the oldest town
//! that has no road to the first one is joined to whichever town or road is
//! nearest over ground that can be walked. The shortest way out of a part of
//! the network always belongs to a minimum spanning tree, so the roads make a
//! tree: every town is reached and no two roads run side by side. Roads that
//! stand already cost nothing, whoever laid them.
//!
//! The Vassal or Steward the player has seated lays the way, by ordinary
//! foundations (`lay.rs`, `crew.rs`). When every town is joined the realm
//! sleeps until a town is founded or lost, or a piece of road goes.
//!
//! Nothing here is saved, like a Vassal's plans: a survey reads only the
//! world, and the rest of a half-laid way is again the shortest one
//! (`search.rs`), so a loaded game lays the same road to its end.
use super::placement::perimeter;
use super::{BuildingKind, Stockpile};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::LandBucket;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod crew;
mod hash;
mod lay;
mod search;
mod survey;
use survey::{Found, Survey};

/// Reference ticks between two looks at one player's roads.
const PERIOD: u64 = 40;
/// Survey steps per tick: what a Vassal's own road survey takes.
const OPERATIONS: usize = 128;
/// Reference ticks before a realm whose towns cannot be joined asks again.
const REST: u64 = 600;
/// A survey that found no way is not repeated before this many times the
/// time it took: ground that stays closed costs a twentieth of a search.
const PATIENCE: u64 = 20;

/// What a survey can use at a tile, including a site to staff.
#[derive(Clone, Copy)]
enum RoadTile {
    Vacant,
    Blocked,
    Standing,
    Foundation(EntityId),
}

impl RoadTile {
    fn stands(self) -> bool {
        matches!(self, Self::Standing | Self::Foundation(_))
    }
}

/// Who lays a player's roads, what stock he leaves untouched, and how many
/// tiles he keeps in work at once.
#[derive(Clone, Copy, Debug)]
pub(super) struct RoadWorks {
    /// The Vassal; `None` leaves the work to a seated Steward.
    pub(super) holder: Option<EntityId>,
    pub(super) reserve: Stockpile,
    pub(super) limit: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Manager {
    realms: BTreeMap<PlayerId, Realm>,
}

impl Manager {
    /// A road, bridge or gate of `player` is gone.
    pub(super) fn ground_changed(&mut self, player: PlayerId) {
        if let Some(realm) = self.realms.get_mut(&player) {
            realm.dirty = true;
        }
    }
}

/// The main roads of one player.
#[derive(Debug, Default)]
struct Realm {
    /// The towns the last survey was made for.
    towns: Vec<EntityId>,
    survey: Option<Box<Survey>>,
    /// Tiles still to be laid, in order from the standing network on.
    way: VecDeque<TileCoord>,
    /// Road foundations not finished yet.
    sites: Vec<EntityId>,
    /// Tiles where a foundation was refused.
    refused: BTreeSet<TileCoord>,
    /// Towns no walk leads to from any other.
    apart: Vec<EntityId>,
    /// Some town can be walked to, and yet no way for a road was found.
    blocked: bool,
    /// The world changed under the plan: survey again.
    dirty: bool,
    retry_at: Option<u64>,
    /// Before this tick, others are left time to staff the foundations.
    crew_at: u64,
}

impl Realm {
    fn finish(&mut self, found: Found, now: u64, rest: u64) {
        self.survey = None;
        for site in found.sites {
            if !self.sites.contains(&site) {
                self.sites.push(site);
            }
        }
        self.way = found.way.into();
        self.apart = found.apart;
        self.blocked = found.blocked;
        self.retry_at = if !self.way.is_empty() {
            None
        } else if self.blocked {
            Some(now + rest.max(PATIENCE * (now - found.started)))
        } else if !self.apart.is_empty() {
            Some(now + rest)
        } else {
            None
        };
    }
}

impl GameWorld {
    pub(super) fn advance_main_roads(&mut self, changed: &mut Vec<EntityId>) {
        let period = self.config.ticks(PERIOD);
        let phase = self.tick.0 % period;
        let due: Vec<PlayerId> = self
            .economy
            .players
            .keys()
            .copied()
            .filter(|player| u64::from(player.0) % period == phase)
            .collect();
        for &player in &due {
            self.review_main_roads(player);
        }
        self.survey_main_roads(&due, OPERATIONS * period as usize);
        for player in due {
            self.lay_main_roads(player, changed);
        }
    }

    /// Starts a survey when the towns or the ground changed.
    fn review_main_roads(&mut self, player: PlayerId) {
        let towns = self.main_road_towns(player);
        if towns.len() < 2 || !self.main_roads_wanted(player, towns[0].1.min) {
            self.economy.main_roads.realms.remove(&player);
            return;
        }
        let ids: Vec<EntityId> = towns.iter().map(|&(id, _)| id).collect();
        let now = self.tick.0;
        let known = self.economy.main_roads.realms.get(&player);
        let moved = known.is_none_or(|realm| realm.towns != ids);
        let dirty = known.is_some_and(|realm| realm.dirty);
        let due = known.is_some_and(|realm| realm.retry_at.is_some_and(|at| at <= now));
        let again = due
            && known.is_some_and(|realm| {
                realm.blocked || self.reaches_another_town(player, &realm.apart, &towns)
            });
        let survey = if moved || dirty || again {
            Some(Box::new(Survey::new(self, player, towns)))
        } else {
            None
        };
        let later = now + self.config.ticks(REST);
        let realm = self.economy.main_roads.realms.entry(player).or_default();
        if moved || again {
            realm.refused.clear();
        }
        if survey.is_some() {
            realm.towns = ids;
            realm.survey = survey;
            realm.way.clear();
            realm.apart.clear();
            realm.blocked = false;
            realm.dirty = false;
            realm.retry_at = None;
        } else if due {
            realm.retry_at = Some(later);
        }
    }

    /// The surveys under way among `due` take their steps side by side: each
    /// reads the world and writes only its own state.
    fn survey_main_roads(&mut self, due: &[PlayerId], operations: usize) {
        let mut polls: Vec<(PlayerId, Realm, Option<Found>)> = Vec::new();
        let realms = &mut self.economy.main_roads.realms;
        for &player in due {
            if realms.get(&player).is_some_and(|r| r.survey.is_some())
                && let Some(realm) = realms.remove(&player)
            {
                polls.push((player, realm, None));
            }
        }
        if polls.is_empty() {
            return;
        }
        {
            let world = &*self;
            crate::game_world::parallel::par_each_mut(&mut polls, |(_, realm, found)| {
                if let Some(survey) = &mut realm.survey {
                    *found = survey.poll(world, &realm.refused, operations);
                }
            });
        }
        let (now, rest) = (self.tick.0, self.config.ticks(REST));
        for (player, mut realm, found) in polls {
            if let Some(found) = found {
                realm.finish(found, now, rest);
            }
            self.economy.main_roads.realms.insert(player, realm);
        }
    }

    /// The finished Town Centers of `player`, oldest first.
    fn main_road_towns(&self, player: PlayerId) -> Vec<(EntityId, TileRect)> {
        self.economy
            .dropoffs
            .get(&(player, BuildingKind::TownCenter))
            .into_iter()
            .flatten()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| b.hp > 0 && b.is_complete())
            .map(|b| (b.id, b.footprint))
            .collect()
    }

    /// Whether some seated manager may lay roads.
    fn main_roads_wanted(&self, player: PlayerId, at: TileCoord) -> bool {
        self.road_works(player, at)
            .is_some_and(|works| works.holder.is_some() || self.steward_at_work(player))
    }

    /// Whether a town cut off so far can now be walked to.
    fn reaches_another_town(
        &self,
        player: PlayerId,
        apart: &[EntityId],
        towns: &[(EntityId, TileRect)],
    ) -> bool {
        towns.iter().any(|&(id, town)| {
            let others: Vec<TileRect> = towns
                .iter()
                .filter(|other| other.0 != id)
                .map(|other| other.1)
                .collect();
            apart.contains(&id) && self.towns_connect(player, town, &others)
        })
    }

    /// Whether a villager can walk from beside `town` to beside one of `others`.
    fn towns_connect(&self, player: PlayerId, town: TileRect, others: &[TileRect]) -> bool {
        let Some(bucket) = LandBucket::for_radius(UnitKind::Villager.collision_radius()) else {
            return false;
        };
        // Tiles on one ground reach the same places: ask once for each.
        let grounds = |rects: &[TileRect]| -> Vec<TileCoord> {
            let mut asked = BTreeSet::new();
            let mut tiles = Vec::new();
            for tile in rects.iter().flat_map(|&rect| perimeter(rect)) {
                if self.tile_passable(tile)
                    && let Some(ground) = self.land_ground(bucket, tile)
                    && asked.insert(ground)
                {
                    tiles.push(tile);
                }
            }
            tiles
        };
        let goals = grounds(others);
        grounds(&[town]).into_iter().any(|from| {
            matches!(
                self.land_reachable_any(player, bucket, from, &goals),
                Ok(true)
            )
        })
    }

    /// A finished road, bridge or gate of `player`, or a road foundation:
    /// ground a road may count on. So is a field, also while it is laid: a
    /// Steward lays them all round a town, so a road ends at its fields.
    fn road_tile(&self, player: PlayerId, tile: TileCoord) -> RoadTile {
        let Some(id) = self.building_at_for(player, tile) else {
            return RoadTile::Vacant;
        };
        let Some(b) = self.economy.buildings.get(&id) else {
            return RoadTile::Blocked;
        };
        if b.player != player || b.hp == 0 {
            return RoadTile::Blocked;
        }
        match b.kind {
            BuildingKind::Road if !b.is_complete() => RoadTile::Foundation(id),
            BuildingKind::Road | BuildingKind::Farm => RoadTile::Standing,
            k if (k == BuildingKind::Bridge || k.is_gate()) && b.is_complete() => {
                RoadTile::Standing
            }
            _ => RoadTile::Blocked,
        }
    }

    /// The Vassal and the main road survey read the same physical
    /// ground as a walker. One land sample supplies all incoming edges
    /// until a change of ground invalidates it.
    pub(in crate::game_world) fn road_ground_open(&self, tile: TileCoord) -> bool {
        !self.economy.blocked_tiles.contains(&tile)
            && self
                .unit_tile_passable(UnitKind::Villager, tile, &|| false)
                .unwrap_or(false)
    }

    pub(in crate::game_world) fn road_ground_step(&self, from: TileCoord, to: TileCoord) -> bool {
        debug_assert_ne!(from, to);
        self.unit_step_clear(UnitKind::Villager, from, to)
            .unwrap_or(false)
    }

    /// Open explored ground where a road foundation can be placed.
    fn road_fits(&self, player: PlayerId, tile: TileCoord, refused: &BTreeSet<TileCoord>) -> bool {
        self.building_at_for(player, tile).is_none() && self.can_pave(player, tile, refused)
    }

    fn can_pave(&self, player: PlayerId, tile: TileCoord, refused: &BTreeSet<TileCoord>) -> bool {
        self.road_ground_open(tile)
            && self.visibility(player, tile) != crate::TileVisibility::Unexplored
            && !refused.contains(&tile)
    }

    /// Whether a walker steps from one tile of a road to the next: no cliff
    /// or bank between them, and no building on either side of a diagonal.
    fn road_step(&self, from: TileCoord, to: TileCoord) -> bool {
        let blocked = |x, y| self.economy.blocked_tiles.contains(&TileCoord::new(x, y));
        self.road_ground_step(from, to)
            && (from.x == to.x
                || from.y == to.y
                || !(blocked(to.x, from.y) || blocked(from.x, to.y)))
    }
}
