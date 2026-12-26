//! What each human seat's client shows (#978, 4.2): its view rectangle and
//! whether it draws single units. Set by the host before every tick, beside
//! `set_human_seats`, and recorded with the commands.
//!
//! A unit is watched, and runs the full model, when it is inside a view at
//! unit zoom, plus `WATCH_MARGIN_TILES`. Entirely fogged views can sleep.
//! A region stays watched for `LEFT_VIEW_TICKS` after a pan or loss of
//! sight and `LEFT_ZOOM_TICKS` after its client leaves unit zoom. Each
//! player keeps only the region it left last.
use crate::GameWorld;
use aoe_core::{ChunkCoord, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect};
use aoe_map::CHUNK_TILES;
use std::collections::BTreeSet;

/// Tiles around a view at unit zoom that are watched too.
pub(crate) const WATCH_MARGIN_TILES: i32 = 16;
/// Reference ticks a region stays watched once its view has moved off it.
const LEFT_VIEW_TICKS: u64 = 40;
/// Reference ticks a region stays watched once its client left unit zoom.
const LEFT_ZOOM_TICKS: u64 = 200;

/// What a probe run leaves out of what no person watches (#1370 B0): rows
/// 3 and 4 of the scale roadmap, run by CI to measure the floor a simplified
/// simulation can reach. Set by the host, off in every real game, never
/// saved or hashed. Like the unwatched tier, it does nothing without a human
/// seat.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum UnwatchedProbe {
    /// Row 1: the game as played.
    #[default]
    AsPlayed,
    /// Row 3: units no person watches do not move (no step, no ride).
    Still,
    /// Row 4: as `Still`, and the economy of land no person watches stops:
    /// no Steward visit, no villager job, no villager route.
    NoEconomy,
    /// Row 3a: as `Still` for military units only; villagers, fishing ships,
    /// traders and transports play on. Prices B3 (armies on the march).
    StillArmies,
}

/// One human client's subscription: `unit_zoom` when it draws single units
/// (`lod_for_viewport` at sprite level), not markers or the map.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HumanView {
    pub player: PlayerId,
    pub region: TileRect,
    pub unit_zoom: bool,
}

impl HumanView {
    /// Whose camera it is when a person has switched the fog off: nobody's
    /// sight limits it, so whatever it shows runs the full model.
    pub const SEES_ALL: PlayerId = PlayerId(u16::MAX);
}

/// A view and the tiles around it that are watched too.
fn with_margin(TileRect { min, max }: TileRect) -> TileRect {
    const M: i32 = WATCH_MARGIN_TILES;
    TileRect::new(
        TileCoord::new(min.x - M, min.y - M),
        TileCoord::new(max.x + M, max.y + M),
    )
}

/// What is left of `parts` outside `hole`, as rectangles that do not overlap.
pub(super) fn without(parts: &[TileRect], hole: TileRect) -> Vec<TileRect> {
    let mut left = Vec::new();
    for &TileRect { min, max } in parts {
        let (x0, x1) = (
            hole.min.x.clamp(min.x, max.x),
            hole.max.x.clamp(min.x, max.x),
        );
        let (y0, y1) = (
            hole.min.y.clamp(min.y, max.y),
            hole.max.y.clamp(min.y, max.y),
        );
        if x0 >= x1 || y0 >= y1 {
            left.push(TileRect::new(min, max));
            continue;
        }
        let rect = |ax, ay, bx, by| TileRect::new(TileCoord::new(ax, ay), TileCoord::new(bx, by));
        left.extend(
            [
                rect(min.x, min.y, max.x, y0),
                rect(min.x, y1, max.x, max.y),
                rect(min.x, y0, x0, y1),
                rect(x1, y0, max.x, y1),
            ]
            .into_iter()
            .filter(|r| r.width() > 0 && r.height() > 0),
        );
    }
    left
}

impl GameWorld {
    /// Never discard part of a view. One sight page (including allied
    /// sight) or one of the viewer's own units in the margin keeps it all
    /// awake. The last loss of sight removes the page from `visible`.
    fn needs_detail(&self, view: &HumanView) -> bool {
        let rect = view.region;
        // Keep full detail for observers without a sight map (`SEES_ALL`) and for
        // oversized regions outside the bounds of client subscriptions.
        let Some(sight) = self.vision.players.get(&view.player) else {
            return true;
        };
        if self.fog_disabled()
            || !rect.valid(self.config.width_tiles, self.config.height_tiles)
            || rect.width().max(rect.height()) > 512
        {
            return true;
        }
        // Sight pages and the spatial index both use 32-tile chunks.
        const {
            assert!(SPATIAL_CHUNK_TILES == 32);
        }
        let first = |n: i32| (n - WATCH_MARGIN_TILES).div_euclid(SPATIAL_CHUNK_TILES);
        let last = |n: i32| (n - 1 + WATCH_MARGIN_TILES).div_euclid(SPATIAL_CHUNK_TILES);
        (first(rect.min.y)..=last(rect.max.y)).any(|y| {
            (first(rect.min.x)..=last(rect.max.x)).any(|x| {
                sight.visible.contains_key(&(x, y))
                    || self
                        .chunks
                        .presence
                        .players(ChunkCoord { x, y })
                        .any(|p| p == view.player)
            })
        })
    }

    /// The views of every connected human client, in a fixed order. A seat
    /// with no subscription (hidden tab, reconnecting) has none.
    pub fn set_human_views(&mut self, views: &[HumanView]) {
        let now = self.tick.0;
        if self.vision.human_views != views {
            self.vision.human_views = views.to_vec();
        }
        // A stationary camera can gain or lose sight. Apply the same wake
        // and grace rules as a pan, without changing the recorded input.
        let mut watched = Vec::new();
        for view in views.iter().filter(|v| v.unit_zoom) {
            if self.needs_detail(view) {
                watched.push(*view);
            } else {
                self.vision.hidden_cameras += 1;
            }
        }
        let old = std::mem::replace(&mut self.vision.watched_views, watched);
        let unchanged = old == self.vision.watched_views;
        let mut uncovered = Vec::new();
        let mut added = false;
        for index in 0..self.vision.watched_views.len() {
            let view = self.vision.watched_views[index];
            // A file can enter the watch margin on a stationary camera.
            // Spatial queries reject the entire rectangle if even one tile
            // lies off the map. Clip the margin before taking pan strips.
            let mut area = with_margin(view.region);
            area.min.x = area.min.x.max(0);
            area.min.y = area.min.y.max(0);
            area.max.x = area.max.x.min(self.config.width_tiles);
            area.max.y = area.max.y.min(self.config.height_tiles);
            if area.min.x >= area.max.x || area.min.y >= area.max.y {
                continue;
            }
            self.deploy_view(area);
            if unchanged || old.contains(&view) {
                continue;
            }
            added = true;
            // What was watched already is awake: a camera that slides wakes
            // only the strips it uncovers.
            let mut fresh = vec![area];
            for before in &old {
                fresh = without(&fresh, with_margin(before.region));
            }
            for &strip in &fresh {
                self.wake_formations_in_view(strip);
            }
            uncovered.extend(fresh);
        }
        if added {
            // The complete new set of cameras is already installed. Check
            // each parked journey once even when several players pan.
            self.wake_trips_in_view(&uncovered);
            self.reveal_commutes();
        }
        for view in old {
            if unchanged || self.vision.watched_views.contains(&view) {
                continue;
            }
            let zoomed_out = views
                .iter()
                .any(|v| v.player == view.player && !v.unit_zoom);
            let grace = if zoomed_out {
                LEFT_ZOOM_TICKS
            } else {
                LEFT_VIEW_TICKS
            };
            let until = now.saturating_add(self.config.ticks(grace));
            // One region per player, the one it left last: a panning client
            // changes its view every subscription, and the regions it left
            // before are covered by the margin of the next.
            let recent = &mut self.vision.recent_views;
            match recent
                .iter_mut()
                .find(|(owner, _, _)| *owner == view.player)
            {
                Some(kept) => *kept = (view.player, view.region, until),
                None => recent.push((view.player, view.region, until)),
            }
        }
        self.vision
            .recent_views
            .retain(|&(_, _, until)| until > now);
    }

    pub fn human_views(&self) -> &[HumanView] {
        &self.vision.human_views
    }

    /// Turns a probe row on (`UnwatchedProbe`); a real game never does.
    pub fn set_unwatched_probe(&mut self, probe: UnwatchedProbe) {
        self.vision.unwatched = probe;
    }

    /// Row 3 or 4: an unwatched bystander never moves.
    pub(crate) fn unwatched_still(&self) -> bool {
        matches!(
            self.vision.unwatched,
            UnwatchedProbe::Still | UnwatchedProbe::NoEconomy
        )
    }

    /// Rows 3, 4 or 3a for the unit at `index`: row 3a holds only soldiers.
    pub(crate) fn unwatched_still_unit(&self, index: usize) -> bool {
        self.unwatched_still()
            || (self.vision.unwatched == UnwatchedProbe::StillArmies
                && !civilian(self.units[index].state.kind))
    }

    /// Row 4, and no person watches `tile`: its economy stops.
    pub(crate) fn unwatched_economy_stops(&self, tile: TileCoord) -> bool {
        self.vision.unwatched == UnwatchedProbe::NoEconomy
            && !self.vision.human_seats.is_empty()
            && !self.watched_tile(tile)
    }

    /// Row 4, and no person watches the unit `id`: its job stops. The probe
    /// is read first, so a real game pays no lookup.
    pub(crate) fn unwatched_unit_stops(&self, id: aoe_core::EntityId) -> bool {
        self.vision.unwatched == UnwatchedProbe::NoEconomy
            && self
                .unit(id)
                .is_some_and(|u| self.unwatched_economy_stops(u.position.tile_floor()))
    }

    /// Row 4, and no person watches any tile of `rect`.
    pub(crate) fn unwatched_land_stops(&self, rect: TileRect) -> bool {
        self.vision.unwatched == UnwatchedProbe::NoEconomy
            && !self.vision.human_seats.is_empty()
            && !self.watched_rect(rect)
    }

    /// Whether a unit on `tile` is watched (see the module comment).
    pub(crate) fn watched_tile(&self, tile: TileCoord) -> bool {
        self.watched_regions()
            .any(|region| within_margin(region, tile))
    }

    /// The active unit views, and the regions just left that are still
    /// watched; each is watched with `WATCH_MARGIN_TILES` around it.
    fn watched_regions(&self) -> impl Iterator<Item = TileRect> + '_ {
        let now = self.tick.0;
        self.vision.watched_views.iter().map(|v| v.region).chain(
            self.vision
                .recent_views
                .iter()
                .filter(move |&&(_, _, until)| until > now)
                .map(|&(_, region, _)| region),
        )
    }

    /// The watched set of #1370 B1, by province: every province with a run
    /// in a chunk of a view at unit zoom (or one just left), or in the ring
    /// of chunks around it, and every province where a unit of a human seat
    /// fights or is fought. An office whose province is not in it is the
    /// candidate for simulation as a group (B2). Diagnostics only for now.
    pub(crate) fn watched_provinces(&self) -> BTreeSet<u64> {
        let provinces = &self.economy.provinces;
        let mut watched = BTreeSet::new();
        for region in self.watched_regions() {
            let (x0, y0) = (
                region.min.x.div_euclid(CHUNK_TILES) - 1,
                region.min.y.div_euclid(CHUNK_TILES) - 1,
            );
            let (x1, y1) = (
                (region.max.x - 1).div_euclid(CHUNK_TILES) + 1,
                (region.max.y - 1).div_euclid(CHUNK_TILES) + 1,
            );
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    watched.extend(provinces.in_chunk(cx, cy));
                }
            }
        }
        let human = |player: PlayerId| self.vision.human_seats.contains(&player);
        for (&id, attacker) in &self.combat.attackers {
            let tile = |id| {
                self.unit(id)
                    .map(|u| (u.player, u.position.tile_floor()))
                    .or_else(|| self.building(id).map(|b| (b.player, b.footprint.min)))
            };
            let (Some(from), Some(to)) = (tile(id), tile(attacker.target)) else {
                continue;
            };
            if human(from.0) || human(to.0) {
                watched.extend(provinces.at(from.1));
                watched.extend(provinces.at(to.1));
            }
        }
        watched
    }

    /// Whether some tile of `rect` is watched (see `watched_tile`).
    pub(crate) fn watched_rect(&self, rect: TileRect) -> bool {
        self.watched_regions().any(|region| {
            rect.min.x < region.max.x + WATCH_MARGIN_TILES
                && rect.max.x > region.min.x - WATCH_MARGIN_TILES
                && rect.min.y < region.max.y + WATCH_MARGIN_TILES
                && rect.max.y > region.min.y - WATCH_MARGIN_TILES
        })
    }
}

fn within_margin(region: TileRect, tile: TileCoord) -> bool {
    tile.x >= region.min.x - WATCH_MARGIN_TILES
        && tile.x < region.max.x + WATCH_MARGIN_TILES
        && tile.y >= region.min.y - WATCH_MARGIN_TILES
        && tile.y < region.max.y + WATCH_MARGIN_TILES
}

/// Villagers, fishing ships, traders and transports: not an army.
fn civilian(kind: crate::UnitKind) -> bool {
    use crate::UnitKind as K;
    matches!(kind, K::Villager | K::FishingShip | K::TransportShip) || kind.is_trader()
}
