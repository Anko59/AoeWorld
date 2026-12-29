//! Slanted bridge pieces, composed once at import from the straight art, so
//! that the game draws them like any other sprite. A bridge that leaves a tile
//! axis keeps its true direction: each piece is one tile long along the major
//! axis and as wide, across the direction of travel, as the straight piece.
//!
//! Stone is taken apart into the far parapet, the deck and the near wall, so
//! walls and pillars stay upright. Timber keeps its planks without the posts,
//! and two posts cut out of the middle piece stand upright along the edges.
use crate::{Error, invalid, pack::atlas::Planes};
mod pieces;
mod raster;
use pieces::Post;
pub(super) use pieces::{Piece, mark};
use raster::compose;

/// Slopes are baked in steps of 1/32 tile per tile, so that two pieces never
/// meet more than about a screen pixel apart.
pub(super) const STEPS: i8 = 32;
/// One cell for every slope from -1 to 1. The middle one is the straight art.
pub(super) const CELLS: usize = 2 * STEPS as usize + 1;
/// Stone: the parapet lines, in tiles from the centre line.
const FAR: f64 = 0.425;
const NEAR: f64 = 0.40;
const DECK: f64 = 0.65;
/// Timber: how high the planks lie, and where the posts stand.
const LIFT: f64 = 10.0;
const POSTS: f64 = 0.55;
/// Timber: fewer touching pixels than this are a leftover, not a plank.
const LOOSE: usize = 40;
/// Stone: from this slope up the walls are seen nearly edge-on, and their
/// coping is laid along both edges instead: the middle of the rail in the art,
/// and the band it covers across the deck.
const EDGE_ON: f64 = 0.75;
const RAIL: f64 = -0.62;
const COPING: std::ops::Range<f64> = 0.56..0.68;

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

/// The upright part of a post: the columns its foot fills over the water,
/// from the pale end grain down.
fn column(art: &Planes, post: &Post) -> [i32; 4] {
    let [x0, y0, x1, y1] = post.0;
    let drawn = |from: i32, to: i32| {
        (from..to)
            .flat_map(move |y| (x0..x1).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                colour(art, [f64::from(x) + 0.5, f64::from(y) + 0.5]).map(|c| (x, y, c))
            })
    };
    let top = drawn(y0, y1)
        .find(|(.., [r, g, ..])| *r > 190 && *g > 180)
        .map_or(y0, |(_, y, _)| y);
    let foot = || drawn(y1 - 14, y1 - 4).map(|(x, ..)| x);
    match (foot().min(), foot().max()) {
        (Some(left), Some(right)) => [left, top, right + 1, y1],
        _ => post.0,
    }
}

/// The wall's coping drawn flat at `[t, w]`, with a shade line on its inside.
fn coping(art: &Planes, g: &Ground, [t, w]: Point) -> Option<[u8; 4]> {
    let across = (w.abs() - COPING.start) / (COPING.end - COPING.start);
    if !(0.0..1.0).contains(&across) {
        return None;
    }
    let [x, y] = g.screen([t, RAIL]);
    // The pale top of the rail is 5 to 11 pixels above its line.
    let [r, g, b, a] = colour(art, [x, y - 5.0 - 6.0 * across])?;
    Some(if across < 0.2 {
        [r / 2, g / 2, b / 2, a]
    } else {
        [r, g, b, a]
    })
}

/// The straight art of one piece, and of the middle piece for its posts.
pub(super) struct Baker {
    pub piece: Piece,
    pub art: Planes,
    pub middle: Planes,
}

impl Baker {
    /// `files` hold the piece and the middle piece.
    pub fn read(piece: Piece, files: [Vec<u8>; 2]) -> Result<Self, Error> {
        let straight = |bytes| -> Result<Planes, Error> {
            let mut stream = crate::sld::Stream::new(bytes)?;
            Ok(super::compose::planes(stream.frame(0)?))
        };
        let [art, middle] = files;
        Ok(Self {
            piece,
            art: straight(art)?,
            middle: straight(middle)?,
        })
    }

    /// Cell `STEPS + k` runs at a slope of `k` steps.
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
        compose(art, &[far, deck, near], &[], 0, |q| {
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
            if g.slope >= EDGE_ON {
                out = deck
                    .source(q)
                    .and_then(|p| coping(art, &g, g.tile(p)))
                    .or(out);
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
        // One whole near-side post of the middle piece serves both edges; the
        // deck hides the foot of the far one.
        let Some(post) = piece.posts(1).iter().find(|post| post.1 > 0.0) else {
            return Err(invalid("DE bridge", piece.end, "no post to lend"));
        };
        let column = column(&self.middle, post);
        let [x0, _, x1, _] = post.0;
        let x = f64::from(x0 + x1) / 2.0;
        let foot = g.screen([g.along(x, POSTS), POSTS])[1] - LIFT;
        let spots: &[f64] = match piece.end {
            0 => &[-0.35, 0.25],
            1 => &[0.0],
            _ => &[-0.25, 0.35],
        };
        let posts: Vec<(f64, Point)> = [-1.0, 1.0]
            .into_iter()
            .flat_map(|edge| spots.iter().map(move |&t| (edge, t)))
            .map(|(edge, t)| {
                let to = g.turned([t, POSTS * edge]);
                (edge, [(to[0] - x).round(), (to[1] - LIFT - foot).round()])
            })
            .collect();
        let boxes: Vec<_> = posts
            .iter()
            .map(|(_, [dx, dy])| {
                let [x0, y0, x1, y1] = column.map(f64::from);
                [x0 + dx, y0 + dy, x1 + dx, y1 + dy]
            })
            .collect();
        let own = piece.posts(piece.end);
        let clear = |p: Point| {
            colour(art, p).filter(|_| !own.iter().any(|post| in_post(art, p, post).is_some()))
        };
        compose(art, &[ground, deck], &boxes, LOOSE, |q| {
            let post = |edge: f64| {
                let [x0, y0, x1, y1] = column.map(f64::from);
                posts
                    .iter()
                    .filter(|post| post.0 == edge)
                    .filter_map(|(_, [dx, dy])| {
                        let [x, y] = [q[0] - dx, q[1] - dy];
                        (x >= x0 && x < x1 && y >= y0 && y < y1)
                            .then(|| colour(&self.middle, [x, y]))?
                    })
                    .next_back()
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

#[cfg(test)]
mod tests;
