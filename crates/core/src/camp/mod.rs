//! A war camp: ordinary buildings a player laid out as a group, placed together.
//! Tiles count from the camp's middle; the caller knows the size of each kind.
use crate::{TileCoord, TileLine, TileRect, gate_follows_y};
use serde::{Deserialize, Deserializer, Serialize};

mod gaps;
pub use gaps::{CampGap, camp_gaps};

/// Camps one player keeps, and buildings in one: guards for frames and saves,
/// not for play. A block of 1,000 buildings with walls stays well below.
pub const MAX_CAMPS: usize = 32;
pub const MAX_CAMP_SITES: usize = 4_096;
pub const MAX_CAMP_NAME_BYTES: usize = 48;
/// The furthest a building may stand from the middle.
pub const CAMP_REACH: i32 = 512;

/// One building of a camp. `kind` is its wire code; `turned` runs a gate along y.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CampSite {
    pub kind: u8,
    pub at: TileCoord,
    pub turned: bool,
}

/// The camps of one player, in the order they were made.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Camps(#[serde(deserialize_with = "bounded_camps")] pub Vec<Camp>);

impl Camps {
    /// Replaces the camp at `index`, adds one behind the last, or takes one
    /// away. False when there is no such place.
    pub fn set(&mut self, index: usize, camp: Option<Camp>) -> bool {
        match camp {
            Some(camp) if index < self.0.len() => self.0[index] = camp,
            Some(camp) if index == self.0.len() && index < MAX_CAMPS => self.0.push(camp),
            None if index < self.0.len() => drop(self.0.remove(index)),
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CampPiece {
    Building,
    Road,
    /// The stronger wall takes the place of the weaker one.
    Wall(u8),
    /// A gate takes the place of the walls it covers, and of a weaker gate.
    Gate(u8),
}

/// What the camp needs to know of a kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CampShape {
    pub size: [i32; 2],
    pub piece: CampPiece,
}

/// Why a building cannot stand there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CampRefusal {
    /// Not a building of a camp, such as a dock or a bridge.
    Kind,
    Taken,
    TooFar,
    Full,
    /// Nothing stands there to move or to turn.
    Nothing,
}

/// One building order of a camp that is placed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CampOrder {
    Building(CampSite),
    /// A straight run of wall or road, both ends included.
    Line {
        kind: u8,
        from: TileCoord,
        to: TileCoord,
    },
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Camp {
    #[serde(deserialize_with = "bounded_name")]
    pub name: String,
    #[serde(deserialize_with = "bounded_sites")]
    pub sites: Vec<CampSite>,
}

impl CampPiece {
    fn is_line(self) -> bool {
        matches!(self, Self::Road | Self::Wall(_))
    }

    /// The game's rule for building over own walls.
    fn replaces(self, old: Self) -> bool {
        match (self, old) {
            (Self::Gate(_), Self::Wall(_)) => true,
            (Self::Wall(new), Self::Wall(old)) | (Self::Gate(new), Self::Gate(old)) => new > old,
            _ => false,
        }
    }
}

impl CampSite {
    pub fn rect(self, shape: CampShape) -> TileRect {
        let [side, depth] = shape.size;
        let turned = self.turned && matches!(shape.piece, CampPiece::Gate(_));
        let [width, height] = if turned { [depth, side] } else { [side, depth] };
        TileRect::from_xywh(self.at.x, self.at.y, width, height)
    }
}

fn meets(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn covers(outer: TileRect, inner: TileRect) -> bool {
    outer.contains(inner.min) && inner.max.x <= outer.max.x && inner.max.y <= outer.max.y
}

fn in_reach(rect: TileRect) -> bool {
    let reach = TileRect::new(
        TileCoord::new(-CAMP_REACH, -CAMP_REACH),
        TileCoord::new(CAMP_REACH, CAMP_REACH),
    );
    covers(reach, rect)
}

impl Camp {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            sites: Vec::new(),
        }
    }

    /// Whether every building is known, in reach and clear of the others.
    pub fn valid(&self, shape: impl Fn(u8) -> Option<CampShape>) -> bool {
        if !valid_name(&self.name) || self.sites.len() > MAX_CAMP_SITES {
            return false;
        }
        let mut taken = std::collections::BTreeSet::new();
        self.sites.iter().all(|site| {
            let Some(rect) = shape(site.kind).map(|shape| site.rect(shape)) else {
                return false;
            };
            in_reach(rect)
                && (rect.min.y..rect.max.y)
                    .all(|y| (rect.min.x..rect.max.x).all(|x| taken.insert((x, y))))
        })
    }

    /// Puts a building down. A wall piece under a gate makes way for it; a gate
    /// follows the walls it meets, as it does on the map.
    pub fn add(
        &mut self,
        kind: u8,
        at: TileCoord,
        shape: impl Fn(u8) -> Option<CampShape>,
    ) -> Result<(), CampRefusal> {
        let own = shape(kind).ok_or(CampRefusal::Kind)?;
        let turned = matches!(own.piece, CampPiece::Gate(_))
            && gate_follows_y(at, own.size[0], |tile| {
                self.sites.iter().any(|site| {
                    shape(site.kind).is_some_and(|old| {
                        matches!(old.piece, CampPiece::Wall(_) | CampPiece::Gate(_))
                            && site.rect(old).contains(tile)
                    })
                })
            });
        self.put(CampSite { kind, at, turned }, shape)
    }

    fn put(
        &mut self,
        site: CampSite,
        shape: impl Fn(u8) -> Option<CampShape>,
    ) -> Result<(), CampRefusal> {
        let own = shape(site.kind).ok_or(CampRefusal::Kind)?;
        let rect = site.rect(own);
        if !in_reach(rect) {
            return Err(CampRefusal::TooFar);
        }
        let mut under = Vec::new();
        for (index, old) in self.sites.iter().enumerate() {
            let Some(shape) = shape(old.kind) else {
                continue;
            };
            let standing = old.rect(shape);
            if !meets(rect, standing) {
                continue;
            }
            if !own.piece.replaces(shape.piece) || !covers(rect, standing) {
                return Err(CampRefusal::Taken);
            }
            under.push(index);
        }
        if self.sites.len() - under.len() >= MAX_CAMP_SITES {
            return Err(CampRefusal::Full);
        }
        for index in under.into_iter().rev() {
            self.sites.remove(index);
        }
        self.sites.push(site);
        Ok(())
    }

    /// Lays a wall or road from one tile to another and says how many pieces it
    /// took. As on the map, pieces that do not fit are skipped.
    pub fn add_line(
        &mut self,
        kind: u8,
        [from, to]: [TileCoord; 2],
        shape: impl Fn(u8) -> Option<CampShape>,
    ) -> Result<usize, CampRefusal> {
        if !shape(kind).is_some_and(|shape| shape.piece.is_line()) {
            return Err(CampRefusal::Kind);
        }
        // A line knows map tiles only, which are never negative.
        let moved = |tile: TileCoord, by: i32| {
            TileCoord::new(tile.x.saturating_add(by), tile.y.saturating_add(by))
        };
        let line = TileLine::new(moved(from, CAMP_REACH), moved(to, CAMP_REACH))
            .ok_or(CampRefusal::TooFar)?;
        let mut last = CampRefusal::Taken;
        let mut laid = 0;
        for tile in line.tiles() {
            match self.add(kind, moved(tile, -CAMP_REACH), &shape) {
                Ok(()) => laid += 1,
                Err(refusal) => last = refusal,
            }
        }
        if laid == 0 { Err(last) } else { Ok(laid) }
    }

    fn index_at(&self, tile: TileCoord, shape: impl Fn(u8) -> Option<CampShape>) -> Option<usize> {
        self.sites
            .iter()
            .position(|site| shape(site.kind).is_some_and(|own| site.rect(own).contains(tile)))
    }

    /// Takes away the building on `tile`.
    pub fn take(
        &mut self,
        tile: TileCoord,
        shape: impl Fn(u8) -> Option<CampShape>,
    ) -> Option<CampSite> {
        let index = self.index_at(tile, shape)?;
        Some(self.sites.remove(index))
    }

    /// Moves the building on `tile` by `step`. It stays where it was when it
    /// does not fit there.
    pub fn shift(
        &mut self,
        tile: TileCoord,
        step: TileCoord,
        shape: impl Fn(u8) -> Option<CampShape>,
    ) -> Result<(), CampRefusal> {
        self.change(tile, shape, |mut site| {
            site.at.x = site.at.x.saturating_add(step.x);
            site.at.y = site.at.y.saturating_add(step.y);
            site
        })
    }

    /// Turns the gate on `tile` about its first tile. Every other building looks
    /// the same from all sides.
    pub fn turn_gate(
        &mut self,
        tile: TileCoord,
        shape: impl Fn(u8) -> Option<CampShape>,
    ) -> Result<(), CampRefusal> {
        let gate = self.index_at(tile, &shape).is_some_and(|index| {
            shape(self.sites[index].kind).is_some_and(|own| matches!(own.piece, CampPiece::Gate(_)))
        });
        if !gate {
            return Err(CampRefusal::Nothing);
        }
        self.change(tile, shape, |site| CampSite {
            turned: !site.turned,
            ..site
        })
    }

    fn change(
        &mut self,
        tile: TileCoord,
        shape: impl Fn(u8) -> Option<CampShape>,
        change: impl FnOnce(CampSite) -> CampSite,
    ) -> Result<(), CampRefusal> {
        let index = self.index_at(tile, &shape).ok_or(CampRefusal::Nothing)?;
        let old = self.sites.remove(index);
        self.put(change(old), shape)
            .inspect_err(|_| self.sites.insert(index, old))
    }

    /// The whole camp a quarter turn further about its middle.
    pub fn turned(&self, shape: impl Fn(u8) -> Option<CampShape>) -> Self {
        let sites = self
            .sites
            .iter()
            .filter_map(|&site| {
                let own = shape(site.kind)?;
                let rect = site.rect(own);
                Some(CampSite {
                    at: TileCoord::new(-rect.max.y, rect.min.x),
                    turned: matches!(own.piece, CampPiece::Gate(_)) && !site.turned,
                    ..site
                })
            })
            .collect();
        Self {
            name: self.name.clone(),
            sites,
        }
    }

    /// The tiles the camp takes, or none for an empty one.
    pub fn bounds(&self, shape: impl Fn(u8) -> Option<CampShape>) -> Option<TileRect> {
        self.sites
            .iter()
            .filter_map(|site| Some(site.rect(shape(site.kind)?)))
            .reduce(|a, b| {
                TileRect::new(
                    TileCoord::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
                    TileCoord::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
                )
            })
    }
}

/// The orders that build `sites`: one for each building, and one for each
/// straight run of wall or road. Gates come last, when their walls are planned.
pub fn camp_orders(sites: &[CampSite], shape: impl Fn(u8) -> Option<CampShape>) -> Vec<CampOrder> {
    let piece = |site: &CampSite| shape(site.kind).map(|shape| shape.piece);
    let mut orders: Vec<_> = sites
        .iter()
        .filter(|site| matches!(piece(site), Some(CampPiece::Building)))
        .map(|&site| CampOrder::Building(site))
        .collect();
    // In reading order the first tile of every run comes before the rest of it.
    // Insert directly so the browser does not need a separate stable sort
    // of (kind, row, column) to bulk-load this set.
    let mut pieces = std::collections::BTreeSet::new();
    for site in sites {
        if piece(site).is_some_and(CampPiece::is_line) {
            pieces.insert((site.kind, site.at.y, site.at.x));
        }
    }
    while let Some((kind, y, x)) = pieces.pop_first() {
        let run = |step: (i32, i32)| {
            (1..)
                .take_while(|i| pieces.contains(&(kind, y + step.1 * i, x + step.0 * i)))
                .count() as i32
        };
        let (along_x, along_y) = (run((1, 0)), run((0, 1)));
        let (step, length) = if along_y > along_x {
            ((0, 1), along_y)
        } else {
            ((1, 0), along_x)
        };
        for i in 1..=length {
            pieces.remove(&(kind, y + step.1 * i, x + step.0 * i));
        }
        orders.push(CampOrder::Line {
            kind,
            from: TileCoord::new(x, y),
            to: TileCoord::new(x + step.0 * length, y + step.1 * length),
        });
    }
    let gates = sites
        .iter()
        .filter(|site| matches!(piece(site), Some(CampPiece::Gate(_))));
    orders.extend(gates.map(|&site| CampOrder::Building(site)));
    orders
}

/// A name of a camp: something to read, on one line.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_CAMP_NAME_BYTES
        && name.trim() == name
        && !name.chars().any(char::is_control)
}

fn bounded_name<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let name = std::borrow::Cow::<str>::deserialize(d)?;
    if !valid_name(&name) {
        return Err(serde::de::Error::custom("invalid camp name"));
    }
    Ok(name.into_owned())
}

fn bounded_sites<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<CampSite>, D::Error> {
    bounded::<_, _, MAX_CAMP_SITES>(d)
}

fn bounded_camps<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Camp>, D::Error> {
    bounded::<_, _, MAX_CAMPS>(d)
}

fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>, const MOST: usize>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct Rows<T, const MOST: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MOST: usize> serde::de::Visitor<'de> for Rows<T, MOST> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "at most {MOST} rows")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut rows: A,
        ) -> Result<Self::Value, A::Error> {
            let mut kept = Vec::new();
            while let Some(row) = rows.next_element()? {
                if kept.len() == MOST {
                    return Err(serde::de::Error::custom("too many rows in a war camp"));
                }
                kept.push(row);
            }
            Ok(kept)
        }
    }
    d.deserialize_seq(Rows::<T, MOST>(std::marker::PhantomData))
}
