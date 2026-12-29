//! Slanted bridge pieces, composed once at import from the straight art, so
//! that the game draws them like any other sprite. A bridge that leaves a tile
//! axis keeps its true direction: each piece is one tile long along the major
//! axis and as wide, across the direction of travel, as the straight piece.
//!
//! Stone is taken apart into the far parapet, the deck and the near wall, so
//! walls and pillars stay upright. Timber keeps its planks without the posts,
//! and two posts cut out of the middle piece stand upright along the edges.
use crate::{Error, dat, invalid, pack::atlas::Planes};

/// Slopes are baked in steps of one sixteenth of a tile per tile, so that two
/// pieces never meet more than a pixel or two apart.
pub(super) const STEPS: i8 = 16;
/// One cell for every slope from -1 to 1. The middle one is the straight art.
pub(super) const CELLS: usize = 2 * STEPS as usize + 1;
const BRIDGES: std::ops::RangeInclusive<i32> = 605..=610;
const SOURCE: &str = "de/s_bridge_";

/// Stone: the parapet lines, in tiles from the centre line.
const FAR: f64 = 0.425;
const NEAR: f64 = 0.40;
const DECK: f64 = 0.65;
/// Timber: how high the planks lie, and where the posts stand.
const LIFT: f64 = 10.0;
const POSTS: f64 = 0.55;

/// A post in the straight timber art, relative to the anchor, and its edge:
/// -1 far, 1 near.
type Post = ([i32; 4], f64);
/// Posts of the top, middle and bottom piece of the two axes.
const POST_BOXES: [[&[Post]; 3]; 2] = [
    [
        &[
            ([4, -46, 17, -27], -1.0),
            ([-37, -33, -26, 11], -1.0),
            ([35, -29, 47, -6], 1.0),
            ([-2, -7, 8, 28], 1.0),
        ],
        &[([-32, -35, -18, -11], -1.0), ([13, -17, 23, 21], 1.0)],
        &[
            ([-21, -41, -10, -16], -1.0),
            ([-63, -20, -50, 3], -1.0),
            ([18, -18, 29, 14], 1.0),
            ([-23, 1, -13, 22], 1.0),
        ],
    ],
    [
        &[
            ([-16, -46, -2, -31], -1.0),
            ([-47, -29, -35, -6], 1.0),
            ([27, -33, 39, 11], -1.0),
            ([-7, -7, 4, 28], 1.0),
        ],
        &[([19, -35, 33, -12], -1.0), ([-23, -17, -12, 21], 1.0)],
        &[
            ([11, -41, 23, -15], -1.0),
            ([-28, -18, -17, 14], 1.0),
            ([50, -20, 65, 2], -1.0),
            ([13, 1, 24, 22], 1.0),
        ],
    ],
];

/// Which straight piece a source file draws.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Piece {
    pub wooden: bool,
    pub along_x: bool,
    /// 0 top, 1 middle, 2 bottom.
    pub end: usize,
}

impl Piece {
    /// `s_bridge_[wood_]{a|b}_{top|middle|bottom}_x1`
    pub fn parse(stem: &str) -> Option<Self> {
        let name = stem.strip_prefix("s_bridge_")?.strip_suffix("_x1")?;
        let (wooden, name) = match name.strip_prefix("wood_") {
            Some(rest) => (true, rest),
            None => (false, name),
        };
        let (axis, end) = name.split_once('_')?;
        Some(Self {
            wooden,
            along_x: match axis {
                "a" => false,
                "b" => true,
                _ => return None,
            },
            end: ["top", "middle", "bottom"].iter().position(|e| *e == end)?,
        })
    }

    /// The middle piece of the same bridge, which lends its posts.
    pub fn middle_stem(self) -> String {
        format!(
            "s_bridge_{}{}_middle_x1",
            if self.wooden { "wood_" } else { "" },
            if self.along_x { "b" } else { "a" },
        )
    }

    fn posts(self, end: usize) -> &'static [Post] {
        POST_BOXES[usize::from(self.along_x)][end]
    }
}

/// Every straight piece of a bridge recipe gets one cell per slope.
pub(super) fn mark(recipes: &mut [dat::BuildingComposition]) {
    for recipe in recipes.iter_mut().filter(|r| BRIDGES.contains(&r.unit_id)) {
        let states = recipe.states.iter_mut().filter(|s| s.role == 5);
        for part in recipe
            .parts
            .iter_mut()
            .chain(states.flat_map(|s| &mut s.parts))
        {
            let stem = part
                .source
                .strip_prefix("de/")
                .and_then(|s| s.strip_suffix(".sld"));
            if part.available
                && part.source.starts_with(SOURCE)
                && stem.and_then(Piece::parse).is_some()
            {
                part.angles = CELLS as u16;
            }
        }
    }
}

type Point = [f64; 2];

/// An affine map of art pixels relative to the anchor.
#[derive(Clone, Copy)]
struct Affine {
    origin: Point,
    x: Point,
    y: Point,
}

impl Affine {
    fn of(f: impl Fn(Point) -> Point) -> Self {
        let origin = f([0.0, 0.0]);
        let [x, y] = [f([1.0, 0.0]), f([0.0, 1.0])];
        Self {
            origin,
            x: [x[0] - origin[0], x[1] - origin[1]],
            y: [y[0] - origin[0], y[1] - origin[1]],
        }
    }

    fn apply(&self, p: Point) -> Point {
        std::array::from_fn(|i| self.origin[i] + self.x[i] * p[0] + self.y[i] * p[1])
    }

    /// The source point drawn at `p`; none when the plane is seen edge-on.
    fn source(&self, p: Point) -> Option<Point> {
        let det = self.x[0] * self.y[1] - self.y[0] * self.x[1];
        if det.abs() < 1e-6 {
            return None;
        }
        let [x, y] = [p[0] - self.origin[0], p[1] - self.origin[1]];
        Some([
            (self.y[1] * x - self.y[0] * y) / det,
            (self.x[0] * y - self.x[1] * x) / det,
        ])
    }
}

/// Ground coordinates of one piece: `t` along travel, `w` across it.
#[derive(Clone, Copy)]
struct Ground {
    /// Art pixels of one tile: the client draws stone at 0.5 and timber at 1.5.
    unit: f64,
    along_x: bool,
    slope: f64,
}

impl Ground {
    fn screen(&self, [t, w]: Point) -> Point {
        let [u, v] = if self.along_x { [t, w] } else { [w, t] };
        [self.unit / 2.0 * (u - v), self.unit / 4.0 * (u + v)]
    }

    fn tile(&self, [x, y]: Point) -> Point {
        let u = (2.0 * y + x) / self.unit;
        let v = (2.0 * y - x) / self.unit;
        if self.along_x { [u, v] } else { [v, u] }
    }

    /// Travel turns onto the bank line; width stays perpendicular to it.
    fn turn(&self, [t, w]: Point) -> Point {
        let s = self.slope;
        let n = (1.0 + s * s).sqrt().recip();
        [t - s * n * w, s * t + n * w]
    }

    fn turned(&self, ground: Point) -> Point {
        self.screen(self.turn(ground))
    }

    /// The deck `lift` pixels above the ground.
    fn deck(&self, lift: f64) -> Affine {
        Affine::of(|[x, y]| {
            let ground = self.tile([x, y + lift]);
            let [from, to] = [self.screen(ground), self.turned(ground)];
            [x + to[0] - from[0], y + to[1] - from[1]]
        })
    }

    /// The `t` at screen column `x` on the line `w`.
    fn along(&self, x: f64, w: f64) -> f64 {
        if self.along_x {
            x / (self.unit / 2.0) + w
        } else {
            w - x / (self.unit / 2.0)
        }
    }

    /// An upright plane standing on the line `w`: its verticals stay vertical.
    fn wall(&self, w: f64) -> Affine {
        Affine::of(|[x, y]| {
            let ground = [self.along(x, w), w];
            let [from, to] = [self.screen(ground), self.turned(ground)];
            [x + to[0] - from[0], y + to[1] - from[1]]
        })
    }
}

/// Where the texel at `p`, relative to the anchor, starts in the planes.
fn texel(art: &Planes, p: Point) -> Option<usize> {
    let x = (p[0] + f64::from(art.hotspot_x)).floor();
    let y = (p[1] + f64::from(art.hotspot_y)).floor();
    (x >= 0.0 && y >= 0.0 && x < f64::from(art.width) && y < f64::from(art.height))
        .then(|| (y as usize * usize::from(art.width) + x as usize) * 4)
}

fn opaque(plane: &[u8], at: usize) -> Option<[u8; 4]> {
    let pixel: [u8; 4] = plane.get(at..at + 4)?.try_into().ok()?;
    (pixel[3] != 0).then_some(pixel)
}

fn colour(art: &Planes, p: Point) -> Option<[u8; 4]> {
    opaque(&art.color, texel(art, p)?)
}

/// Planks are brown or olive; posts are grey with a pale end grain.
fn post_colour([r, g, b, _]: [u8; 4]) -> bool {
    let [r, g, b] = [r, g, b].map(f64::from);
    (r > 190.0 && g > 180.0) || !(r > b * 1.25 && r + g > 70.0)
}

fn in_post(art: &Planes, p: Point, post: &Post) -> Option<[u8; 4]> {
    let [x0, y0, x1, y1] = post.0.map(f64::from);
    (p[0] >= x0 && p[0] < x1 && p[1] >= y0 && p[1] < y1)
        .then(|| colour(art, p))?
        .filter(|&pixel| post_colour(pixel))
}

/// The straight art of one piece, and of the middle piece for its posts.
pub(super) struct Baker {
    pub piece: Piece,
    pub art: Planes,
    pub middle: Planes,
}

impl Baker {
    pub fn read(piece: Piece, paths: &[std::path::PathBuf; 2]) -> Result<Self, Error> {
        let straight = |path| -> Result<Planes, Error> {
            let mut stream = crate::sld::Stream::new(super::read_bounded(path)?)?;
            Ok(super::compose::planes(stream.frame(0)?))
        };
        Ok(Self {
            piece,
            art: straight(&paths[0])?,
            middle: straight(&paths[1])?,
        })
    }

    /// Cell `STEPS + k` runs at a slope of `k` sixteenths.
    pub fn frame(&self, index: usize) -> Result<Planes, Error> {
        if index >= CELLS {
            return Err(invalid("DE bridge", index, "no such slope"));
        }
        let step = index as i32 - i32::from(STEPS);
        if step == 0 {
            return Ok(self.art.clone());
        }
        let ground = Ground {
            unit: if self.piece.wooden { 64.0 } else { 192.0 },
            along_x: self.piece.along_x,
            slope: f64::from(step) / f64::from(STEPS),
        };
        if self.piece.wooden {
            self.timber(ground)
        } else {
            self.stone(ground)
        }
    }

    fn stone(&self, g: Ground) -> Result<Planes, Error> {
        let art = &self.art;
        let [far, deck, near] = [g.wall(-FAR), g.deck(0.0), g.wall(NEAR)];
        compose(art, &[far, deck, near], &[], |q| {
            let mut out = None;
            for (map, keep) in [
                (far, [f64::NEG_INFINITY, -FAR]),
                (deck, [-DECK, DECK]),
                (near, [NEAR, f64::INFINITY]),
            ] {
                if let Some(p) = map.source(q) {
                    let w = g.tile(p)[1];
                    if w >= keep[0] && w <= keep[1] {
                        out = colour(art, p).or(out);
                    }
                }
            }
            // One even shadow along the near edge: the shadows of the
            // straight pieces saw when they are turned.
            let shadow = deck
                .source([q[0] + 22.0, q[1] - 18.0])
                .map(|p| g.tile(p))
                .is_some_and(|[t, w]| (-0.5..0.5).contains(&t) && (-0.5..=0.52).contains(&w));
            (out, if shadow { 70 } else { 0 })
        })
    }

    fn timber(&self, g: Ground) -> Result<Planes, Error> {
        let (art, piece) = (&self.art, self.piece);
        let (ground, deck) = (g.deck(0.0), g.deck(LIFT));
        // Where the two posts of the middle piece move to.
        let mut posts: Vec<(Post, Point)> = Vec::new();
        for post in piece.posts(1) {
            let ([x0, _, x1, _], edge) = *post;
            let x = f64::from(x0 + x1) / 2.0;
            let w = POSTS * edge;
            let foot = g.screen([g.along(x, w), w])[1] - LIFT;
            let spots: &[f64] = match piece.end {
                0 => &[-0.35, 0.25],
                1 => &[0.0],
                _ => &[-0.25, 0.35],
            };
            for &t in spots {
                let to = g.turned([t, w]);
                posts.push((*post, [(to[0] - x).round(), (to[1] - LIFT - foot).round()]));
            }
        }
        let boxes: Vec<_> = posts
            .iter()
            .map(|(([x0, y0, x1, y1], _), [dx, dy])| {
                [
                    f64::from(*x0) + dx,
                    f64::from(*y0) + dy,
                    f64::from(*x1) + dx,
                    f64::from(*y1) + dy,
                ]
            })
            .collect();
        let own = piece.posts(piece.end);
        let clear = |p: Point| {
            colour(art, p).filter(|_| !own.iter().any(|post| in_post(art, p, post).is_some()))
        };
        compose(art, &[ground, deck], &boxes, |q| {
            let post = |edge: f64| {
                posts
                    .iter()
                    .filter(|(post, _)| post.1 == edge)
                    .filter_map(|(post, [dx, dy])| {
                        in_post(&self.middle, [q[0] - dx, q[1] - dy], post)
                    })
                    .last()
            };
            let mut out = post(-1.0);
            if let Some(p) = deck.source(q)
                && colour(art, p).is_some()
            {
                let [t, w] = g.tile([p[0], p[1] + LIFT]);
                if w.abs() <= 0.75 {
                    // A plank hidden by a post is taken from further along.
                    let here = g.screen([t, w]);
                    let plank = [0.0, 0.5, -0.5, 0.3, -0.3, 0.75, -0.75]
                        .into_iter()
                        .find_map(|shift| {
                            let there = g.screen([t + shift, w]);
                            clear([there[0] + p[0] - here[0], there[1] + p[1] - here[1]])
                        });
                    out = plank.or(out);
                }
            }
            out = post(1.0).or(out);
            let shadow = ground
                .source(q)
                .and_then(|p| opaque(&art.shadow, texel(art, p)?))
                .map_or(0, |pixel| pixel[3]);
            (out, shadow)
        })
    }
}

/// Rasterize over everything the maps and the moved posts can reach, then
/// crop to what was drawn.
fn compose(
    art: &Planes,
    maps: &[Affine],
    boxes: &[[f64; 4]],
    pixel: impl Fn(Point) -> (Option<[u8; 4]>, u8),
) -> Result<Planes, Error> {
    let left = -f64::from(art.hotspot_x);
    let top = -f64::from(art.hotspot_y);
    let corners = [left, left + f64::from(art.width)]
        .into_iter()
        .flat_map(|x| [top, top + f64::from(art.height)].map(|y| [x, y]));
    let mut reach = [0.0_f64; 4];
    let points = corners
        .flat_map(|c| maps.iter().map(move |map| map.apply(c)))
        .chain(boxes.iter().flat_map(|b| [[b[0], b[1]], [b[2], b[3]]]));
    for [x, y] in points {
        reach = [
            reach[0].min(x),
            reach[1].min(y),
            reach[2].max(x),
            reach[3].max(y),
        ];
    }
    // The stone shadow falls a little beyond the deck.
    let [x0, y0] = [reach[0] - 32.0, reach[1] - 32.0].map(|v| v.floor() as i32);
    let [x1, y1] = [reach[2] + 32.0, reach[3] + 32.0].map(|v| v.ceil() as i32);
    if x1 - x0 > 2044 || y1 - y0 > 2044 {
        return Err(invalid("DE bridge", 0, "baked extent bound"));
    }
    let mut drawn = Vec::new();
    let mut bounds = [x1, y1, x0, y0];
    for y in y0..y1 {
        for x in x0..x1 {
            let (colour, shadow) = pixel([f64::from(x) + 0.5, f64::from(y) + 0.5]);
            if colour.is_none() && shadow == 0 {
                continue;
            }
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x + 1),
                bounds[3].max(y + 1),
            ];
            drawn.push((x, y, colour, shadow));
        }
    }
    if drawn.is_empty() {
        return Ok(Planes::blank(1, 1, 0, 0));
    }
    let [left, top, right, bottom] = bounds;
    let width = (right - left) as u16;
    let mut out = Planes::blank(width, (bottom - top) as u16, -left, -top);
    for (x, y, colour, shadow) in drawn {
        let at = ((y - top) as usize * usize::from(width) + (x - left) as usize) * 4;
        if let Some(colour) = colour {
            out.color[at..at + 4].copy_from_slice(&colour);
        }
        out.shadow[at + 3] = shadow;
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
