//! Turning a per-pixel rule into cropped planes.
use super::{Affine, Point};
use crate::{Error, invalid, pack::atlas::Planes};

type Texel = (i32, i32, Option<[u8; 4]>, u8);

/// Rasterize over everything the maps and the moved posts can reach, then
/// crop to what was drawn.
pub(super) fn compose(
    art: &Planes,
    maps: &[Affine],
    boxes: &[[f64; 4]],
    least: usize,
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
    for y in y0..y1 {
        for x in x0..x1 {
            let (colour, shadow) = pixel([f64::from(x) + 0.5, f64::from(y) + 0.5]);
            if colour.is_none() && shadow == 0 {
                continue;
            }
            drawn.push((x, y, colour, shadow));
        }
    }
    drop_loose(&mut drawn, [x0, y0], [x1 - x0, y1 - y0], least);
    let mut bounds = [x1, y1, x0, y0];
    for &(x, y, ..) in &drawn {
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x + 1),
            bounds[3].max(y + 1),
        ];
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

/// Drop specks and dashes of fewer than `least` pixels that touch nothing
/// else: leftovers of ropes and shadows once a piece is taken apart.
fn drop_loose(drawn: &mut Vec<Texel>, origin: [i32; 2], size: [i32; 2], least: usize) {
    let at = |x: i32, y: i32| {
        let [x, y] = [x - origin[0], y - origin[1]];
        (x >= 0 && y >= 0 && x < size[0] && y < size[1]).then(|| (y * size[0] + x) as usize)
    };
    // 0 empty, otherwise one more than the pixel's place in `drawn`.
    let mut place = vec![0; (size[0] * size[1]) as usize];
    for (i, &(x, y, ..)) in drawn.iter().enumerate() {
        if let Some(cell) = at(x, y) {
            place[cell] = i + 1;
        }
    }
    let mut seen = vec![false; drawn.len()];
    let mut keep = vec![true; drawn.len()];
    for start in 0..drawn.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut group = vec![start];
        let mut next = 0;
        while let Some(&i) = group.get(next) {
            next += 1;
            let (x, y, ..) = drawn[i];
            for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                let Some(found) = at(x + dx, y + dy).and_then(|cell| place[cell].checked_sub(1))
                else {
                    continue;
                };
                if !std::mem::replace(&mut seen[found], true) {
                    group.push(found);
                }
            }
        }
        if group.len() < least {
            for i in group {
                keep[i] = false;
            }
        }
    }
    let mut keep = keep.into_iter();
    drawn.retain(|_| keep.next().unwrap_or(true));
}
