//! Placement feedback and construction orders use only resident map knowledge.
use super::{Client, orders::send, owner};
use crate::{building_ui, playground::game::map};
use aoe_core::{EntityId, ScreenPoint, TileCoord, TileRect};
pub(crate) mod compound;
pub(crate) mod editor;
mod fields;
pub(crate) mod preview;
pub(crate) mod strategic;

use aoe_protocol::{BuildingKind, ConstructionState, GameplayClientMessage as Message, UnitKind};

#[inline(never)]
pub(super) fn builders(client: &Client) -> Vec<EntityId> {
    selected_of(client, UnitKind::builds)
}

/// Selected own villagers, who also hunt and farm.
#[inline(never)]
pub(super) fn villagers(client: &Client) -> Vec<EntityId> {
    selected_of(client, |kind| kind == UnitKind::Villager)
}

/// Selected own Fishing Ships, the builders of Fish Traps.
#[inline(never)]
pub(super) fn ship_builders(client: &Client) -> Vec<EntityId> {
    selected_of(client, |kind| kind == UnitKind::FishingShip)
}

fn selected_of(client: &Client, fits: fn(UnitKind) -> bool) -> Vec<EntityId> {
    client
        .selected
        .units
        .iter()
        .copied()
        .filter(|id| {
            client
                .units
                .get(id)
                .is_some_and(|u| u.player == owner(client) && u.hp > 0 && fits(u.kind))
        })
        .collect()
}

#[inline(never)]
pub(super) fn completed(client: &Client) -> u32 {
    super::own_buildings(client, owner(client))
        .filter(|b| !b.kind.is_imported() && b.construction == ConstructionState::Complete)
        .fold(0, |mask, b| mask | (1 << b.kind as u8))
}

#[inline(never)]
pub(super) fn allows_land_placement(client: &Client) -> bool {
    crate::playground::game::strategic::active(client)
        || client.selected.units.iter().any(|id| {
            client
                .units
                .get(id)
                .is_some_and(|u| u.player == owner(client) && u.kind.builds())
        })
}

#[inline(never)]
pub(super) fn enabled(client: &Client, kind: BuildingKind, count: u32) -> bool {
    let Some(player) = client
        .village
        .players
        .iter()
        .find(|p| p.player == owner(client))
    else {
        return false;
    };
    let land = allows_land_placement(client);
    let fishing = !ship_builders(client).is_empty();
    building_ui::availability::BuildMenu::new(Some(player), completed(client), land, fishing)
        .enabled(kind, count)
}

#[inline(never)]
pub(super) fn arm(client: &mut Client, kind: BuildingKind) {
    if enabled(client, kind, 1) {
        arm_ready(client, kind);
    }
}

fn arm_ready(client: &mut Client, kind: BuildingKind) {
    client.village.garrison_cursor = false;
    client.village.far_placement = crate::playground::game::strategic::active(client);
    client.village.placement = Some(kind);
    client.village.compound = None;
    client.village.repeat_placement = false;
    client.village.fields_ordered.clear();
    client.village.wall_start = None;
    client.village.clear_move_cursor();
    client.village.unload_cursor = false;
    let _ = client.canvas.set_attribute("data-order-mode", "build");
    let _ = client.canvas.remove_attribute("data-camp");
}

/// Ends a placement and every other armed cursor with the one on the screen.
#[inline(never)]
pub(in super::super) fn cancel(client: &mut Client) {
    client.village.clear_move_cursor();
    client.village.garrison_cursor = false;
    client.village.unload_cursor = false;
    client.village.far_placement = false;
    client.village.placement = None;
    client.village.compound = None;
    client.village.repeat_placement = false;
    client.village.fields_ordered.clear();
    client.village.wall_start = None;
    let _ = client.canvas.set_attribute("data-order-mode", "");
}

#[inline(never)]
pub(super) fn origin(client: &Client, point: ScreenPoint) -> Option<TileCoord> {
    let p = map::world_at_screen(client, point)?;
    Some(TileCoord::new(p[0].floor() as i32, p[1].floor() as i32))
}

fn meets(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

/// The tiles `kind` takes at `origin`. A gate turns to follow the own wall
/// there, by the rule the server applies to the order.
#[inline(never)]
pub(super) fn footprint(client: &Client, kind: BuildingKind, origin: TileCoord) -> TileRect {
    let vertical = kind.is_gate() && {
        let side = building_ui::rules(kind).side;
        let around = TileRect::from_xywh(origin.x - 2, origin.y - 2, side + 4, side + 4);
        let walls: Vec<_> = client
            .village
            .buildings
            .iter()
            .filter(|b| {
                b.player == owner(client)
                    && (b.kind.is_wall() || b.kind.is_gate())
                    && meets(b.footprint, around)
            })
            .map(|b| b.footprint)
            .collect();
        aoe_core::gate_follows_y(origin, side, |tile| walls.iter().any(|w| w.contains(tile)))
    };
    building_ui::footprint(kind, origin, vertical)
}

#[inline(never)]
pub(super) fn valid(client: &Client, kind: BuildingKind, origin: TileCoord) -> bool {
    let footprint = footprint(client, kind, origin);
    fits(client, kind, footprint, &standing(client, footprint))
}

/// The known buildings that reach into `area`.
fn standing(client: &Client, area: TileRect) -> Vec<&aoe_protocol::GameplayBuildingState> {
    let buildings = client.village.buildings.iter();
    buildings.filter(|b| meets(b.footprint, area)).collect()
}

/// `valid` for an exact `footprint`, where the caller looked up what is `near`.
fn fits(
    client: &Client,
    kind: BuildingKind,
    footprint: TileRect,
    near: &[&aoe_protocol::GameplayBuildingState],
) -> bool {
    let shoreline = kind == BuildingKind::Dock
        || (kind.is_imported()
            && building_ui::content::native_roster().is_some_and(|native| {
                aoe_simulation::BuildingKind::from_code(kind as u8)
                    .and_then(|kind| native.owner()?.building(kind))
                    .is_some_and(|row| row.shoreline)
            }));
    if super::relics::ground(client)
        .iter()
        .any(|relic| footprint.contains(relic.position.tile_floor()))
    {
        return false;
    }
    let (mut land, mut water) = (false, false);
    let valid = building_ui::footprint_valid(
        footprint,
        [client.config.width_tiles, client.config.height_tiles],
        |tile| {
            if client.fog.state([tile.x, tile.y]) == 0 {
                return false;
            }
            let ground = map::terrain_tile(client, tile.x, tile.y).map_or(
                client.map_content_hash.is_none()
                    && !shoreline
                    && !matches!(kind, BuildingKind::Bridge | BuildingKind::FishTrap),
                |t| {
                    let wet = t.water != aoe_map::WaterKind::None;
                    water |= wet;
                    land |= t.passable && t.water == aoe_map::WaterKind::None;
                    // A Fish Trap stands on open water only.
                    if kind == BuildingKind::FishTrap {
                        wet
                    } else if t.material == aoe_map::GroundMaterial::Ford && !crosses_shallows(kind)
                    {
                        // DE: nothing but walls, roads and gates stands on shallows.
                        false
                    } else {
                        t.passable || ((shoreline || kind == BuildingKind::Bridge) && wet)
                    }
                },
            );
            ground
                // Fish remain gather targets, but do not collide with Docks or decks.
                && map::feedback::blocker_at(client, tile).is_none_or(|object| {
                    matches!(object, aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish)
                })
                // Units never invalidate a foundation (they step aside), except
                // under a Dock, which the server still refuses over units.
                && (!shoreline
                    || !client
                        .units
                        .values()
                        .any(|u| u.hp > 0 && u.position.tile_floor() == tile))
                // Own walls make way for a gate, and palisade for stone.
                && near.iter().filter(|b| b.contains_tile(tile)).all(|b| {
                    b.player == owner(client)
                        && building_ui::replaces(kind, b.kind)
                        && footprint.contains(b.footprint.min)
                        && b.footprint.max.x <= footprint.max.x
                        && b.footprint.max.y <= footprint.max.y
                })
        },
    );
    valid && (!shoreline || land && water)
}

/// Wall and road segments and gates may cross a ford; the server's ground rule
/// matches (`validate_dry_footprint`).
fn crosses_shallows(kind: BuildingKind) -> bool {
    kind.is_line() || kind.is_gate()
}

#[inline(never)]
pub(super) fn tiles(client: &Client, at: TileCoord) -> Option<Vec<TileCoord>> {
    if client.village.placement == Some(BuildingKind::Bridge) {
        let from = client.village.wall_start.unwrap_or(at);
        aoe_core::snap_bridge_start(
            from,
            at,
            |tile| {
                map::terrain_tile(client, tile.x, tile.y)
                    .map(|t| t.water != aoe_map::WaterKind::None)
            },
            |span| {
                let tiles = span.tiles();
                Span::new(client, BuildingKind::Bridge, &tiles).valid()
            },
        )
        .map(|span| span.tiles())
        .or_else(|| aoe_core::raster_bridge_line(from, at))
    } else if client.village.placement.is_some_and(BuildingKind::is_line) {
        building_ui::wall_tiles(client.village.wall_start.unwrap_or(at), at)
    } else {
        Some(vec![at])
    }
}

#[inline(never)]
pub(super) fn tile_valid(
    client: &Client,
    kind: BuildingKind,
    tiles: &[TileCoord],
    i: usize,
) -> bool {
    let tile = tiles[i];
    valid(client, kind, tile)
        && (kind != BuildingKind::Bridge
            || map::terrain_tile(client, tile.x, tile.y).is_some_and(|t| {
                if i == 0 || i + 1 == tiles.len() {
                    t.passable && t.water == aoe_map::WaterKind::None
                } else {
                    t.water != aoe_map::WaterKind::None
                }
            }))
}

/// What an order over `tiles` would do. A wall or road lays the pieces that
/// fit and skips the rest; anything else needs all of its tiles.
pub(super) struct Span {
    kind: BuildingKind,
    geometry: bool,
    affordable: bool,
    fits: Vec<bool>,
}

impl Span {
    pub(super) fn new(client: &Client, kind: BuildingKind, tiles: &[TileCoord]) -> Self {
        let bridge = kind == BuildingKind::Bridge;
        let fits: Vec<_> = (0..tiles.len())
            .map(|i| tile_valid(client, kind, tiles, i))
            .collect();
        let paid = if bridge {
            tiles.len().saturating_sub(2)
        } else if kind.is_wall() {
            fits.iter().filter(|fits| **fits).count().max(1)
        } else {
            tiles.len()
        };
        let geometry = !bridge
            || tiles
                .first()
                .zip(tiles.last())
                .is_some_and(|(&from, &to)| aoe_core::BridgeSpan::new(from, to).is_some());
        Self {
            kind,
            geometry,
            affordable: geometry && paid > 0 && enabled(client, kind, paid as u32),
            fits,
        }
    }

    pub(super) fn laid(&self) -> usize {
        self.fits.iter().filter(|fits| **fits).count()
    }

    pub(super) fn valid(&self) -> bool {
        self.affordable
            && self.laid() > 0
            && (self.kind.is_wall() || self.laid() == self.fits.len())
    }
}

#[inline(never)]
pub(in super::super) fn place(client: &mut Client, point: ScreenPoint, release: bool, shift: bool) {
    let Some(kind) = client.village.placement else {
        return;
    };
    client.village.repeat_placement |= shift;
    if release
        && (!(kind.is_line() || kind == BuildingKind::Bridge)
            || client.village.wall_start.is_none())
    {
        return;
    }
    client.village.shift = shift;
    let Some(fields::Aim { at, .. }) = fields::aim(client, point) else {
        return;
    };
    if client.village.compound.is_some() {
        return compound::place(client, at, shift);
    }
    if kind.is_line() || kind == BuildingKind::Bridge {
        if !release && client.village.wall_start.is_none() {
            client.village.wall_start = Some(at);
            return;
        }
        // A stationary release keeps the first endpoint armed: a second click
        // also finishes a line, for pointer devices that cannot hold a drag.
        if release && client.village.wall_start == Some(at) {
            return;
        }
    }
    let Some(tiles) = tiles(client, at) else {
        return;
    };
    if !Span::new(client, kind, &tiles).valid() {
        return;
    }
    let far = crate::playground::game::strategic::active(client);
    let sequence = client.next_sequence;
    // The selection outlives the zoom: its villagers build from afar too.
    // Without one, a far order goes to whoever is free near the site.
    let builder_ids = if kind == BuildingKind::FishTrap {
        ship_builders(client)
    } else {
        builders(client)
    };
    if !builder_group_fits(client, builder_ids.len()) {
        return;
    }
    let crew = builder_ids.len();
    let message = if kind == BuildingKind::Bridge {
        Message::BuildBridgeOrder {
            sequence,
            builder_ids,
            from: tiles[0],
            to: tiles[tiles.len() - 1],
            queued: shift,
        }
    } else if kind.is_line() {
        Message::BuildWallOrder {
            sequence,
            builder_ids,
            kind,
            from: client.village.wall_start.unwrap_or(at),
            to: at,
            queued: shift,
        }
    } else {
        Message::BuildOrder {
            sequence,
            builder_ids,
            kind,
            origin: at,
            queued: shift,
        }
    };
    if send(client, message) {
        fields::ordered(client, kind, at);
        if far {
            client.village.pending_far_builds.insert(sequence, crew);
            strategic::submitting();
        }
    }
    if shift {
        client.village.repeat_placement = true;
        client.village.wall_start = None;
    } else {
        cancel(client);
    }
}

fn builder_group_fits(client: &mut Client, count: usize) -> bool {
    if count <= aoe_protocol::MAX_BUILD_GROUP {
        return true;
    }
    client.status = "Select fewer workers for this building order.".into();
    false
}

/// Foundations take precedence over gather/move; completed farms receive a farmer.
pub(super) fn target(
    client: &Client,
    point: ScreenPoint,
) -> Option<&aoe_protocol::GameplayBuildingState> {
    let at = origin(client, point)?;
    // A site laid over an own wall is meant, not the wall still standing there.
    client
        .village
        .buildings
        .iter()
        .filter(|b| b.player == owner(client) && b.footprint.contains(at))
        .min_by_key(|b| b.construction == ConstructionState::Complete)
}

#[inline(never)]
pub(super) fn interact(client: &mut Client, point: ScreenPoint) -> bool {
    let mut ids = builders(client);
    if ids.is_empty() {
        // Fishing Ships build and work Fish Traps the way villagers do farms.
        ids = ship_builders(client);
    }
    if ids.is_empty() || client.village.move_cursor {
        return false;
    }
    let Some(b) = target(client, point) else {
        return false;
    };
    let trap = b.kind == BuildingKind::FishTrap;
    if client
        .units
        .get(&ids[0])
        .is_none_or(|u| u.kind.builds() == trap)
    {
        return false;
    }
    let (id, unfinished, farm) = (
        b.id,
        b.construction == ConstructionState::UnderConstruction || b.hp < b.max_hp,
        matches!(b.kind, BuildingKind::Farm | BuildingKind::FishTrap),
    );
    if unfinished {
        if !builder_group_fits(client, ids.len()) {
            return true;
        }
        let sequence = client.next_sequence;
        send(
            client,
            Message::ConstructOrder {
                sequence,
                builder_ids: ids,
                building_id: id,
            },
        );
    } else if farm {
        // An Engineer lays and repairs a farm; only a villager works it.
        let crew = if trap { ids } else { villagers(client) };
        let Some(&worker) = crew.first() else {
            return false;
        };
        let sequence = client.next_sequence;
        send(
            client,
            Message::FarmOrder {
                sequence,
                entity_id: worker,
                farm_id: id,
            },
        );
    }
    unfinished || farm
}
