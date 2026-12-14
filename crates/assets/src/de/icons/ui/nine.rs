//! Symmetric 9-slice frames cut from each family's own panels. The raw panels
//! have asymmetric right edges (chains, end caps) and an emblem in the stone
//! centre, so the left and top borders are kept and mirrored, and the centre
//! is sampled away from the emblem.
use super::*;

/// Border thickness taken from the art, and the edge and centre samples; a frame is
/// border, sample, border wide (192 px), sliced at the 48-px border.
const BORDER: usize = 48;
const CENTRE: usize = 96;
pub(super) const SIDE: usize = BORDER * 2 + CENTRE;
/// Where the edge samples start inside the border band.
const TOP_SKIP: usize = 40;
const LEFT_SKIP: usize = 20;
/// Stone panels carry an emblem in the middle: sample beside it.
const STONE_CENTRE: (usize, usize) = (BORDER + 14, BORDER + 60);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Parchment,
    Stone,
    Table,
}

impl Kind {
    pub(super) fn name(self) -> &'static str {
        match self {
            Kind::Parchment => "parchment",
            Kind::Stone => "stone",
            Kind::Table => "table",
        }
    }

    /// The kind a nine-slice source id (`de/interface/nine/<FAMILY>-<kind>.png`) names.
    pub(super) fn of_id(id: &str) -> Option<Kind> {
        let stem = id
            .strip_prefix("de/interface/nine/")?
            .strip_suffix(".png")?;
        [Kind::Parchment, Kind::Stone, Kind::Table]
            .into_iter()
            .find(|kind| stem.ends_with(&format!("-{}", kind.name())))
    }
}

struct Image<'a> {
    pixels: &'a [u8],
    stride: usize,
    x: usize,
    y: usize,
}

impl Image<'_> {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let at = ((self.y + y) * self.stride + self.x + x) * 4;
        [
            self.pixels[at],
            self.pixels[at + 1],
            self.pixels[at + 2],
            self.pixels[at + 3],
        ]
    }
}

/// Cut the 192 x 192 frame of `kind` from a decoded panel.
pub(super) fn cut(panel: &Planes, kind: Kind) -> Result<Planes, Error> {
    let stride = usize::from(panel.width);
    let rows = usize::from(panel.height);
    let (mut left, mut top, mut right, mut bottom) = (stride, rows, 0, 0);
    for y in 0..rows {
        for x in 0..stride {
            if panel.color[(y * stride + x) * 4 + 3] != 0 {
                (left, top) = (left.min(x), top.min(y));
                (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
            }
        }
    }
    if right <= left || bottom <= top {
        return Err(invalid("DE interface", 0, "empty panel"));
    }
    let (width, height) = (right - left, bottom - top);
    let image = Image {
        pixels: &panel.color,
        stride,
        x: left,
        y: top,
    };
    let (centre_x, centre_y) = match kind {
        Kind::Stone => STONE_CENTRE,
        _ => (width / 3, (height / 2).saturating_sub(CENTRE / 2)),
    };
    let half = width / 2;
    if half < BORDER + TOP_SKIP + CENTRE
        || height < BORDER + LEFT_SKIP + CENTRE
        || height < 2 * BORDER
        || centre_x + CENTRE > width
        || centre_y + CENTRE > height
    {
        return Err(invalid("DE interface", 0, "panel too small for a 9-slice"));
    }
    let mut out = Planes::blank(SIDE as u16, SIDE as u16, 0, 0);
    let mut put = |from: (usize, usize), to: (usize, usize), size: (usize, usize), flip: bool| {
        for row in 0..size.1 {
            for column in 0..size.0 {
                let source = image.at(from.0 + column, from.1 + row);
                let column = if flip { size.0 - 1 - column } else { column };
                let at = ((to.1 + row) * SIDE + to.0 + column) * 4;
                out.color[at..at + 4].copy_from_slice(&source);
            }
        }
    };
    let (b, c) = (BORDER, CENTRE);
    let rows_at = [(0, 0), (b + LEFT_SKIP, b), (height - b, b + c)];
    for (index, (from_y, to_y)) in rows_at.into_iter().enumerate() {
        // Left column, then its mirror on the right, so side ornaments are symmetric.
        let size = if index == 1 { (b, c) } else { (b, b) };
        put((0, from_y), (0, to_y), size, false);
        put((0, from_y), (b + c, to_y), size, true);
    }
    put((b + TOP_SKIP, 0), (b, 0), (c, b), false);
    put((b + TOP_SKIP, height - b), (b, b + c), (c, b), false);
    put((centre_x, centre_y), (b, b), (c, c), false);
    Ok(out)
}

#[cfg(test)]
mod tests;
