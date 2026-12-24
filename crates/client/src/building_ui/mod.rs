//! Building presentation decisions. The server remains authoritative.
pub(crate) mod availability;
pub(crate) mod content;

use aoe_core::TileCoord;
use aoe_protocol::BuildingKind;
use aoe_protocol::Stockpile;

/// The art kind of a standing building of `kind`, which is open when it is a
/// gate whose authoritative state says so.
pub fn gate_kind(
    kind: BuildingKind,
    open: bool,
    progress: u16,
) -> Option<aoe_rendering::SceneUnitKind> {
    use aoe_rendering::SceneUnitKind as Art;
    (kind.is_gate() && gate_sprite_slot(open, progress).is_some()).then_some(
        if kind == BuildingKind::StoneGate {
            Art::OpenStoneGate
        } else {
            Art::OpenPalisadeGate
        },
    )
}

/// A stone wall or gate under construction draws its foundation art.
pub fn stone_foundation(kind: BuildingKind, progress: u16) -> Option<aoe_rendering::SceneUnitKind> {
    stone_slot(kind, progress, false).map(|slot| aoe_rendering::SceneUnitKind::building(slot as u8))
}

pub fn gate_sprite_slot(open: bool, progress: u16) -> Option<u8> {
    (open && progress == 1000).then_some(42)
}

/// Only visible gates with changed authoritative art inputs are recomputed.
#[derive(Default)]
pub(crate) struct GateArt {
    entries: std::collections::BTreeMap<aoe_core::EntityId, (bool, u16, Option<u8>)>,
    updates: u64,
}
impl GateArt {
    pub fn observe(
        &mut self,
        id: aoe_core::EntityId,
        open: bool,
        progress: u16,
        visible: bool,
    ) -> Option<u8> {
        if !visible {
            return None;
        }
        if let Some(&(old_open, old_progress, slot)) = self.entries.get(&id)
            && (old_open, old_progress) == (open, progress)
        {
            return slot;
        }
        if self.entries.len() == aoe_protocol::MAX_ECONOMY_BUILDINGS
            && !self.entries.contains_key(&id)
        {
            self.entries.clear();
        }
        let slot = gate_sprite_slot(open, progress);
        self.entries.insert(id, (open, progress, slot));
        self.updates += 1;
        slot
    }
    #[cfg(test)]
    pub fn updates(&self) -> u64 {
        self.updates
    }
}

#[inline(never)]
pub fn rules(kind: BuildingKind) -> aoe_simulation::BrowserBuilding {
    if kind.is_imported()
        && let Some(native) = content::native_roster()
        && let Some(native_kind) = aoe_simulation::BuildingKind::from_code(kind as u8)
        && let Some(row) = native.owner().and_then(|seat| seat.building(native_kind))
    {
        return aoe_simulation::BrowserBuilding::imported(native_kind, row);
    }
    let rules = content::menu_rules();
    rules
        .buildings
        .get(kind as usize)
        .copied()
        .unwrap_or(rules.buildings[BuildingKind::House as usize])
}
pub(crate) fn tower_base_defence(kind: BuildingKind) -> Option<[f64; 3]> {
    use aoe_simulation::BuildingKind as Native;
    let stats = aoe_simulation::building_combat(match kind {
        BuildingKind::WatchTower => Native::WatchTower,
        BuildingKind::GuardTower => Native::GuardTower,
        BuildingKind::Keep => Native::Keep,
        _ => return None,
    });
    Some([
        f64::from(stats.attack?.attack),
        f64::from(stats.melee_armour),
        f64::from(stats.pierce_armour),
    ])
}

#[inline(never)]
pub fn stock(s: aoe_simulation::Stockpile) -> Stockpile {
    Stockpile {
        food: s.food,
        wood: s.wood,
        gold: s.gold,
        stone: s.stone,
    }
}

#[inline(never)]
pub fn affordable(have: Stockpile, need: Stockpile) -> bool {
    have.food >= need.food
        && have.wood >= need.wood
        && have.gold >= need.gold
        && have.stone >= need.stone
}

/// Market trade panel numbers for wood, food and stone, in groups of three:
/// gold prices per 100 units, buy enable flags, sell enable flags, the gold a
/// buy of 100 costs, and the gold a sell of 100 pays. Commission lives in
/// `MarketRules`, so the client only displays these numbers. Buttons stay
/// disabled unless the selected building is the owner's completed Market; the
/// server decides.
#[inline(never)]
pub fn market_panel(
    market_owned_complete: bool,
    prices: aoe_protocol::MarketPrices,
    have: Stockpile,
    researched: aoe_protocol::TechMask,
) -> [f64; 15] {
    let rules = aoe_simulation::MARKET_RULES;
    let mut panel = [0.0; 15];
    for (i, (resource, price)) in [
        (have.wood, prices.wood),
        (have.food, prices.food),
        (have.stone, prices.stone),
    ]
    .into_iter()
    .enumerate()
    {
        let buy_cost = rules.buy_cost_with(price, researched);
        let sell_proceeds = rules.sell_proceeds_with(price, researched);
        let buy = have.gold >= buy_cost;
        let sell = resource >= rules.trade_amount;
        panel[i] = f64::from(price);
        panel[3 + i] = f64::from(u8::from(market_owned_complete && buy));
        panel[6 + i] = f64::from(u8::from(market_owned_complete && sell));
        panel[9 + i] = f64::from(buy_cost);
        panel[12 + i] = f64::from(sell_proceeds);
    }
    panel
}

/// The tiles of `kind` placed at `origin`; a `vertical` gate runs along y.
#[inline(never)]
pub fn footprint(kind: BuildingKind, origin: TileCoord, vertical: bool) -> aoe_core::TileRect {
    let rules = rules(kind);
    let (width, height) = if vertical {
        (rules.depth, rules.side)
    } else {
        (rules.side, rules.depth)
    };
    aoe_core::TileRect::from_xywh(origin.x, origin.y, width, height)
}

#[inline(never)]
pub fn footprint_valid(
    footprint: aoe_core::TileRect,
    bounds: [i32; 2],
    mut free: impl FnMut(TileCoord) -> bool,
) -> bool {
    footprint.valid(bounds[0], bounds[1])
        && (footprint.min.y..footprint.max.y)
            .all(|y| (footprint.min.x..footprint.max.x).all(|x| free(TileCoord::new(x, y))))
}

/// The simulation's rule: which own building may `kind` be placed over?
pub fn replaces(kind: BuildingKind, old: BuildingKind) -> bool {
    let native = |kind: BuildingKind| aoe_simulation::BuildingKind::from_code(kind as u8);
    native(kind)
        .zip(native(old))
        .is_some_and(|(kind, old)| kind.replaces(old))
}

/// DE stone wall (71) and gate (72 closed, 73 open). Rubble and foundations
/// reuse the palisade art: the wall's generic 1x1 foundation (9) and rubble
/// (20), the gate's construction (43) and rubble (37).
fn stone_slot(kind: BuildingKind, progress: u16, rubble: bool) -> Option<usize> {
    let (standing, rubble_slot, building) = match kind {
        BuildingKind::StoneWall => (71, 20, 9),
        BuildingKind::StoneGate => (72, 37, 43),
        _ => return None,
    };
    Some(if rubble {
        rubble_slot
    } else if progress < 1000 {
        building
    } else {
        standing
    })
}

/// Standing kinds, four foundation sizes, then rubble kinds.
#[inline(never)]
pub fn sprite_slot(kind: BuildingKind, progress: u16, rubble: bool) -> usize {
    let kind = if kind.is_imported() {
        BuildingKind::House
    } else {
        kind
    };
    if kind == BuildingKind::FishTrap {
        return if rubble {
            92
        } else if progress < 1000 {
            93
        } else {
            91
        };
    }
    if let Some(slot) = stone_slot(kind, progress, rubble) {
        return slot;
    }
    if matches!(kind, BuildingKind::GuardTower | BuildingKind::Keep) {
        return if rubble {
            96 + usize::from(kind == BuildingKind::Keep)
        } else if progress < 1000 {
            9
        } else {
            94 + usize::from(kind == BuildingKind::Keep)
        };
    }
    // The Wonder has one DE architecture for every age: standing, rubble, foundation.
    if kind == BuildingKind::Wonder {
        return if rubble {
            89
        } else if progress < 1000 {
            90
        } else {
            88
        };
    }
    if kind == BuildingKind::Road {
        return 9;
    }
    if kind == BuildingKind::Bridge {
        return if rubble {
            20
        } else if progress < 1000 {
            9
        } else {
            66
        };
    }
    if kind as usize >= 16 {
        return if rubble {
            49 + kind as usize - 16
        } else if progress < 1000 {
            9 + rules(kind).side as usize - 1
        } else {
            45 + kind as usize - 16
        };
    }
    if kind == BuildingKind::Dock {
        return if rubble {
            25
        } else if progress < 1000 {
            24
        } else {
            23
        };
    }
    if kind == BuildingKind::PalisadeGate && progress < 1000 && !rubble {
        43
    } else if rubble {
        if kind as usize <= 8 {
            13 + kind as usize
        } else {
            22 + kind as usize
        }
    } else if progress < 1000 {
        9 + rules(kind).side as usize - 1
    } else {
        if kind as usize <= 8 {
            kind as usize
        } else {
            16 + kind as usize
        }
    }
}

#[inline(never)]
pub fn wall_tiles(from: TileCoord, to: TileCoord) -> Option<Vec<TileCoord>> {
    Some(aoe_core::TileLine::new(from, to)?.tiles().collect())
}

#[cfg(test)]
mod tests;

/// DE's five palisade silhouettes: /, backslash, junction, horizontal, vertical.
/// The junction is the corner post; it also closes both ends of a wall.
#[inline(never)]
pub fn wall_frame(at: TileCoord, mut occupied: impl FnMut(TileCoord) -> bool) -> u8 {
    let mut frame = None;
    let mut joined = 0;
    for (dx, dy, next) in [
        (0, 1, 0),
        (0, -1, 0),
        (1, 0, 1),
        (-1, 0, 1),
        (1, 1, 4),
        (-1, -1, 4),
        (1, -1, 3),
        (-1, 1, 3),
    ] {
        if occupied(TileCoord::new(at.x + dx, at.y + dy)) {
            if frame.is_some_and(|old| old != next) {
                return 2;
            }
            frame = Some(next);
            joined += 1;
        }
    }
    frame.filter(|_| joined > 1).unwrap_or(2)
}

/// Gate axis occupies bit 4, leaving construction stages in the low bits.
pub fn building_facing(
    kind: BuildingKind,
    progress: u16,
    footprint: aoe_core::TileRect,
    occupied: impl FnMut(TileCoord) -> bool,
) -> u8 {
    let frame = if progress < 1000 {
        (u32::from(progress) * 3 / 1000) as u8
    } else if kind.is_wall() {
        wall_frame(footprint.min, occupied)
    } else {
        0
    };
    frame
        | if kind.is_gate() && footprint.height() > footprint.width() {
            16
        } else {
            0
        }
}

/// Age choices share the dat's architectural families; camps already use age2
/// art in Dark Age because DE has no age1 camp sprites.
#[inline(never)]
pub fn age_sprite_slot(
    kind: BuildingKind,
    progress: u16,
    rubble: bool,
    age: aoe_protocol::Age,
) -> usize {
    let kind = if kind.is_imported() {
        BuildingKind::House
    } else {
        kind
    };
    const LATE: [[u8; 20]; 2] = [
        [
            53, 54, 55, 56, 57, 5, 58, 7, 8, 59, 60, 61, 62, 63, 30, 31, 45, 64, 47, 48,
        ],
        [
            74, 75, 76, 77, 78, 5, 79, 7, 8, 80, 81, 82, 83, 84, 30, 31, 45, 85, 86, 87,
        ],
    ];
    if kind == BuildingKind::Road {
        return 9;
    }
    if kind.is_tower()
        || matches!(
            kind,
            BuildingKind::Bridge | BuildingKind::Wonder | BuildingKind::FishTrap
        )
    {
        return sprite_slot(kind, progress, rubble);
    }
    if let Some(slot) = stone_slot(kind, progress, rubble) {
        return slot;
    }
    if progress == 1000 && !rubble && age >= aoe_protocol::Age::Castle {
        return LATE[usize::from(age == aoe_protocol::Age::Imperial)][kind as usize] as usize;
    }
    const FEUDAL: [u8; 16] = [38, 39, 2, 3, 40, 5, 41, 7, 8, 44, 26, 27, 28, 29, 30, 31];
    if kind as usize >= 16 {
        return if rubble {
            49 + kind as usize - 16
        } else if progress < 1000 {
            9 + rules(kind).side as usize - 1
        } else {
            45 + kind as usize - 16
        };
    }
    if progress == 1000 && !rubble && age >= aoe_protocol::Age::Feudal {
        usize::from(FEUDAL[kind as usize])
    } else {
        sprite_slot(kind, progress, rubble)
    }
}

/// Share cap ordering between the ghost and the completed native sprite deck.
pub fn bridge_piece(tiles: &[TileCoord], index: usize) -> aoe_rendering::SceneUnitKind {
    let Some((&first, &last)) = tiles.first().zip(tiles.last()) else {
        return aoe_rendering::SceneUnitKind::bridge(true, 1);
    };
    let along_x = first.x.abs_diff(last.x) >= first.y.abs_diff(last.y);
    let reverse = if along_x {
        first.x > last.x
    } else {
        first.y > last.y
    };
    let piece = if index == 0 {
        0
    } else if index + 1 == tiles.len() {
        2
    } else {
        1
    };
    aoe_rendering::SceneUnitKind::bridge(along_x, if reverse { 2 - piece } else { piece })
}
