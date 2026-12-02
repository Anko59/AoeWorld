use super::*;
use crate::{
    GAME_TILE_METERS, REFERENCE_WALK_METERS_PER_SECOND_DENOMINATOR,
    REFERENCE_WALK_METERS_PER_SECOND_NUMERATOR, WaterKind,
};
use paths::{UNREACHABLE, walkable};
use window::{Bank, Surface};

// The source width plus room for banks and the procedural channel warp.
const CHANNEL_TILES: i32 = (crate::MAX_RIVER_WIDTH_UNITS / 256) as i32 + 4;

pub(super) type Contacts = BTreeMap<(u64, u64), Contact>;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Route {
    kind: CrossingKind,
    steps: u32,
    height: i32,
    from: TileCoord,
    to: TileCoord,
}

impl Route {
    pub fn land_steps(self) -> Option<u32> {
        (self.kind == CrossingKind::Pass).then_some(self.steps)
    }

    fn between(
        kind: CrossingKind,
        a: Bank,
        b: Bank,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<Self> {
        Some(Self {
            steps: a
                .steps
                .checked_add(b.steps)?
                .checked_add(from.x.abs_diff(to.x) + from.y.abs_diff(to.y))?,
            kind,
            height: a.surface.height.max(b.surface.height),
            from,
            to,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Contact {
    pub direct: bool,
    pub seam: bool,
    pub height: i32,
    pub route: Option<Route>,
}

pub(super) fn insert(contacts: &mut Contacts, pair: (u64, u64), contact: Contact) {
    contacts
        .entry(pair)
        .and_modify(|previous| {
            previous.direct |= contact.direct;
            previous.seam |= contact.seam;
            previous.height = previous.height.min(contact.height);
            if let Some(route) = contact.route {
                previous.route = Some(previous.route.map_or(route, |old| old.min(route)));
            }
        })
        .or_insert(contact);
}

pub(super) fn record(contacts: &mut Contacts, a: u64, b: u64, mut contact: Contact) {
    if a > b
        && let Some(route) = &mut contact.route
    {
        std::mem::swap(&mut route.from, &mut route.to);
    }
    insert(contacts, (a.min(b), a.max(b)), contact);
}

fn adjacent(contacts: &mut Contacts, a: Bank, b: Bank, from: TileCoord, to: TileCoord, seam: bool) {
    if a.id == 0 || b.id == 0 || a.id == b.id {
        return;
    }
    let height = a.surface.height.max(b.surface.height);
    let route = if walkable(a.surface, b.surface) {
        Route::between(CrossingKind::Pass, a, b, from, to)
    } else {
        None
    };
    record(
        contacts,
        a.id,
        b.id,
        Contact {
            direct: true,
            seam,
            height,
            route,
        },
    );
}

pub(super) fn local(window: &Window, ids: &[u64], steps: &[u32]) -> Contacts {
    let mut contacts = Contacts::new();
    let bank = |at: TileCoord| {
        let index = window.index(at);
        Bank {
            id: ids[index],
            surface: window.surfaces[index],
            steps: steps[index],
        }
    };
    for (index, &id) in ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let tile = window.tile(index);
        let from = bank(tile);
        for direction in [TileCoord::new(1, 0), TileCoord::new(0, 1)] {
            let next = TileCoord::new(tile.x + direction.x, tile.y + direction.y);
            if !window.inside(next) {
                continue;
            }
            let to = bank(next);
            if to.id != 0 {
                adjacent(&mut contacts, from, to, tile, next, false);
            } else if to.surface.water == WaterKind::River
                && let Some(far) = scan_bank(window, &bank, next, direction)
            {
                across_river(
                    &mut contacts,
                    from,
                    far.bank,
                    tile,
                    far.at,
                    far.walkable && walkable(from.surface, to.surface),
                );
            }
        }
    }
    contacts
}

/// First land on an inward ray, with any intervening river counted.
#[derive(Clone, Copy)]
pub(super) struct Edge {
    at: TileCoord,
    bank: Bank,
    edge_surface: Surface,
    river_width: i32,
    walkable: bool,
}

pub(super) fn edge(
    window: &Window,
    ids: &[u64],
    steps: &[u32],
    at: TileCoord,
    direction: TileCoord,
) -> Option<Edge> {
    scan_bank(
        window,
        &|tile| {
            let index = window.index(tile);
            Bank {
                id: ids[index],
                surface: window.surfaces[index],
                steps: steps[index],
            }
        },
        at,
        direction,
    )
}

fn scan_bank(
    window: &Window,
    bank: &impl Fn(TileCoord) -> Bank,
    start: TileCoord,
    direction: TileCoord,
) -> Option<Edge> {
    let edge_surface = bank(start).surface;
    let mut previous = edge_surface;
    let mut passable = true;
    for river_width in 0..=CHANNEL_TILES {
        let at = TileCoord::new(
            start.x + direction.x * river_width,
            start.y + direction.y * river_width,
        );
        if !window.inside(at) {
            break;
        }
        let next = bank(at);
        passable &= walkable(previous, next.surface);
        if next.id != 0 {
            return Some(Edge {
                at,
                bank: next,
                edge_surface,
                river_width,
                walkable: passable,
            });
        }
        if next.surface.water != WaterKind::River {
            break;
        }
        previous = next.surface;
    }
    None
}

fn across_river(
    contacts: &mut Contacts,
    a: Bank,
    b: Bank,
    from: TileCoord,
    to: TileCoord,
    passable: bool,
) {
    if a.id == b.id {
        return;
    }
    record(
        contacts,
        a.id,
        b.id,
        Contact {
            direct: false,
            seam: false,
            height: a.surface.height.max(b.surface.height),
            route: if passable {
                Route::between(CrossingKind::Ford, a, b, from, to)
            } else {
                None
            },
        },
    );
}

pub(super) fn seam(
    left: &WindowResult,
    right: &WindowResult,
    horizontal: bool,
    contacts: &mut Contacts,
) {
    let (a, b) = if horizontal { (3, 0) } else { (2, 1) };
    for (&a, &b) in left.boundary[a].iter().zip(&right.boundary[b]) {
        let (Some(a), Some(b)) = (a, b) else { continue };
        match a.river_width + b.river_width {
            0 => adjacent(contacts, a.bank, b.bank, a.at, b.at, true),
            width if width <= CHANNEL_TILES => across_river(
                contacts,
                a.bank,
                b.bank,
                a.at,
                b.at,
                a.walkable && b.walkable && walkable(a.edge_surface, b.edge_surface),
            ),
            _ => {}
        }
    }
}

pub(super) fn redirect(contact: &mut Contact, a: u32, b: u32) {
    contact.route = contact.route.and_then(|route| {
        if a == UNREACHABLE || b == UNREACHABLE {
            return None;
        }
        let steps = route.steps.checked_add(a)?.checked_add(b)?;
        Some(Route { steps, ..route })
    });
}

pub(super) fn connect(
    provinces: &mut [Province],
    contacts: Contacts,
) -> Result<(), EnvironmentPageError> {
    for ((a, b), contact) in contacts {
        let a_index = provinces
            .binary_search_by_key(&a, |p| p.id)
            .map_err(|_| EnvironmentPageError::Invalid)?;
        let b_index = provinces
            .binary_search_by_key(&b, |p| p.id)
            .map_err(|_| EnvironmentPageError::Invalid)?;
        let crossing = contact.route.map(|route| ProvinceCrossing {
            from: route.from,
            to: route.to,
            kind: route.kind,
            walking_seconds: (route.steps
                * GAME_TILE_METERS
                * REFERENCE_WALK_METERS_PER_SECOND_DENOMINATOR)
                .div_ceil(REFERENCE_WALK_METERS_PER_SECOND_NUMERATOR),
        });
        provinces[a_index]
            .neighbors
            .push(ProvinceNeighbor { id: b, crossing });
        provinces[b_index].neighbors.push(ProvinceNeighbor {
            id: a,
            crossing: crossing.map(|c| ProvinceCrossing {
                from: c.to,
                to: c.from,
                ..c
            }),
        });
    }
    Ok(())
}
