//! The three saved-state challenges and the deterministic rule that cuts each from a stage list
//! (#2316 task 7). A save is read into a `StageList` (players, finished buildings, units), so the
//! rule sees positions, kinds and owners, never orders or hit points.
//!
//! Windows are `WINDOW` tiles square on a grid of `STRIDE` tiles, scanned in row-major order; an
//! equal score keeps the first window, so one list always gives one rectangle. "Army" is every
//! unit that eats upkeep (`UnitKind::needs_food_upkeep`: soldiers, ships, Scouts, Monks, Captains).
//!
//! - `battle`: the window where the most army units stand outside the strongest army present,
//!   with at least two players holding `MIN_ARMY` army units each (the largest contested fight).
//! - `river`: the same score among windows with at least `RIVER_TILES` river tiles (a reach of
//!   river, counted tile by tile), with at least one army unit of two players each (armies near
//!   the water; the list cannot tell the banks apart).
//! - `economy`: `ECONOMY` tiles square around the Town Center whose owner has the most Villagers
//!   in it (lowest player, then footprint, on a tie), clamped to the map.
use aoe_core::{FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, TileRect};
use aoe_simulation::{BuildingKind, StageList, StageUnit, UnitKind};
use std::collections::BTreeMap;

pub const WINDOW: i32 = 96;
const STRIDE: i32 = 24;
const MIN_ARMY: usize = 3;
const RIVER_TILES: usize = 24;
const ECONOMY: i32 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Challenge {
    Battle,
    River,
    Economy,
}

impl std::str::FromStr for Challenge {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value {
            "battle" => Ok(Self::Battle),
            "river" => Ok(Self::River),
            "economy" => Ok(Self::Economy),
            _ => Err("expected battle, river or economy".into()),
        }
    }
}

impl Challenge {
    pub fn name(self) -> &'static str {
        match self {
            Self::Battle => "battle",
            Self::River => "river",
            Self::Economy => "economy",
        }
    }
}

fn tile_of(unit: &StageUnit) -> TileCoord {
    TileCoord::new(
        unit.position.x.div_euclid(FIXED_SUBUNITS_PER_TILE),
        unit.position.y.div_euclid(FIXED_SUBUNITS_PER_TILE),
    )
}

/// The rectangle of `challenge` on a `side` tiles square map, or `None` when the list holds no
/// such place. `river` says whether a tile is river water; only `River` calls it.
pub fn choose(
    list: &StageList,
    challenge: Challenge,
    side: i32,
    river: &dyn Fn(TileCoord) -> bool,
) -> Option<TileRect> {
    match challenge {
        Challenge::Economy => economy(list, side),
        Challenge::Battle => fights(list, side, MIN_ARMY, &|_| true),
        Challenge::River => fights(list, side, 1, &|rect| watery(rect, river)),
    }
}

fn watery(rect: TileRect, river: &dyn Fn(TileCoord) -> bool) -> bool {
    let mut wet = 0;
    for y in rect.min.y..rect.max.y {
        for x in rect.min.x..rect.max.x {
            wet += usize::from(river(TileCoord::new(x, y)));
            if wet >= RIVER_TILES {
                return true;
            }
        }
    }
    false
}

fn fights(
    list: &StageList,
    side: i32,
    min_army: usize,
    accept: &dyn Fn(TileRect) -> bool,
) -> Option<TileRect> {
    let army: Vec<(TileCoord, PlayerId)> = list
        .units
        .iter()
        .filter(|unit| unit.kind.needs_food_upkeep())
        .map(|unit| (tile_of(unit), unit.player))
        .collect();
    let size = WINDOW.min(side);
    let mut ranked: Vec<(usize, TileRect)> = Vec::new();
    for y in (0..=side - size).step_by(STRIDE as usize) {
        for x in (0..=side - size).step_by(STRIDE as usize) {
            let rect = TileRect::from_xywh(x, y, size, size);
            let mut per_player: BTreeMap<PlayerId, usize> = BTreeMap::new();
            for (tile, player) in &army {
                if rect.contains(*tile) {
                    *per_player.entry(*player).or_default() += 1;
                }
            }
            if per_player.values().filter(|&&n| n >= min_army).count() < 2 {
                continue;
            }
            let total: usize = per_player.values().sum();
            let strongest = per_player.values().copied().max().unwrap_or(0);
            ranked.push((total - strongest, rect));
        }
    }
    // Highest score first, scan order on a tie (the sort is stable); the river test is the
    // costly one, so it runs only down the ranking.
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    ranked
        .into_iter()
        .find(|(_, rect)| accept(*rect))
        .map(|(_, rect)| rect)
}

fn economy(list: &StageList, side: i32) -> Option<TileRect> {
    let mut centers: Vec<_> = list
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::TownCenter)
        .collect();
    centers.sort_by_key(|b| (b.player, b.footprint.min.y, b.footprint.min.x));
    let size = ECONOMY.min(side);
    let mut best: Option<(usize, TileRect)> = None;
    for center in centers {
        let x = (center.footprint.min.x - size / 2).clamp(0, side - size);
        let y = (center.footprint.min.y - size / 2).clamp(0, side - size);
        let rect = TileRect::from_xywh(x, y, size, size);
        let villagers = list
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Villager && u.player == center.player)
            .filter(|u| rect.contains(tile_of(u)))
            .count();
        if villagers > 0 && best.is_none_or(|(most, _)| villagers > most) {
            best = Some((villagers, rect));
        }
    }
    best.map(|(_, rect)| rect)
}

/// The part of `list` inside `rect`, in the tiles of a map cut at `rect`: the units standing in
/// it, the buildings wholly in it and the players that own a unit there.
pub fn cut_list(list: &StageList, rect: TileRect) -> StageList {
    let (dx, dy) = (
        rect.min.x * FIXED_SUBUNITS_PER_TILE,
        rect.min.y * FIXED_SUBUNITS_PER_TILE,
    );
    let units: Vec<StageUnit> = list
        .units
        .iter()
        .filter(|unit| rect.contains(tile_of(unit)))
        .map(|unit| {
            let mut unit = unit.clone();
            unit.position.x -= dx;
            unit.position.y -= dy;
            unit
        })
        .collect();
    let buildings = list
        .buildings
        .iter()
        .filter(|b| {
            b.footprint.min.x >= rect.min.x
                && b.footprint.min.y >= rect.min.y
                && b.footprint.max.x <= rect.max.x
                && b.footprint.max.y <= rect.max.y
        })
        .map(|b| {
            let mut b = b.clone();
            for corner in [&mut b.footprint.min, &mut b.footprint.max] {
                corner.x -= rect.min.x;
                corner.y -= rect.min.y;
            }
            b
        })
        .collect::<Vec<_>>();
    let players: Vec<_> = list
        .players
        .iter()
        .filter(|player| units.iter().any(|unit| unit.player == player.player))
        .cloned()
        .collect();
    // A player with buildings alone keeps its civilisation: some of them only it has.
    let owners: std::collections::BTreeSet<_> = units
        .iter()
        .map(|unit| unit.player)
        .chain(buildings.iter().map(|building| building.player))
        .collect();
    StageList {
        version: list.version,
        tick: list.tick,
        // They name the tiles of the whole map.
        resources: None,
        players,
        buildings,
        units,
        civilisations: list.civilisations.clone().map(|mut named| {
            named.seats.retain(|(player, _)| owners.contains(player));
            named
        }),
    }
}
