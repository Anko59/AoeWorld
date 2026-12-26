//! The game's own mouse cursors, in both sizes the install ships.
use super::*;

/// Every cursor file the browser draws, by its name without the size. Which
/// order shows which one is `web/interface/controls/cursors.js`.
pub(super) const NAMES: [&str; 24] = [
    "default",
    "action",
    "attack",
    "attack_move",
    "patrol",
    "hunt",
    "gather",
    "gather_meat",
    "fish",
    "chop",
    "mine_gold",
    "mine_stone",
    "food",
    "wood",
    "gold",
    "stone",
    "build",
    "repair",
    "garrison",
    "board",
    "unboard",
    "convert",
    "flag",
    "flare",
];
/// The sizes in the file names. `flag32x32.cur` itself holds 48 pixels.
pub(super) const VARIANTS: [u8; 2] = [32, 48];

pub(super) fn add_sources(sources: &mut BTreeMap<String, Source>, install: &Path) {
    for name in NAMES {
        for variant in VARIANTS {
            let file = format!("{name}{variant}x{variant}.cur");
            add(
                sources,
                format!("de/interface/cursors/{file}"),
                install.join("resources/_common/cursors").join(file),
                Role::Cursor(name, variant),
            );
        }
    }
}

/// One square 32-bit cursor. The planes' hot spot is the pixel that points.
pub(super) fn decode(bytes: &[u8]) -> Result<Planes, Error> {
    const FORMAT: &str = "DE cursor";
    const DIRECTORY: usize = 22;
    const DIB: usize = 40;
    const OFFSET: usize = DIRECTORY + DIB;
    let header = crate::slice(bytes, 0, OFFSET, FORMAT)?;
    let side = usize::from(header[6]);
    let pixels = side * side * 4;
    // The 1-bit mask pads every row to four bytes.
    let mask = side.div_ceil(32) * 4 * side;
    let hot = [10, 12].map(|at| u16::from_le_bytes([header[at], header[at + 1]]));
    if !matches!(side, 32 | 48)
        || bytes.len() != OFFSET + pixels + mask
        || header[..6] != [0, 0, 2, 0, 1, 0]
        || usize::from(header[7]) != side
        || header[8..10] != [0, 0]
        || hot.iter().any(|&at| usize::from(at) >= side)
        || crate::u32_at(bytes, 14, FORMAT)? as usize != DIB + pixels + mask
        || crate::u32_at(bytes, 18, FORMAT)? as usize != DIRECTORY
        || crate::u32_at(bytes, 22, FORMAT)? as usize != DIB
        || crate::u32_at(bytes, 26, FORMAT)? as usize != side
        || crate::u32_at(bytes, 30, FORMAT)? as usize != side * 2
        || header[34..38] != [1, 0, 32, 0]
        || crate::u32_at(bytes, 38, FORMAT)? != 0
    {
        return Err(invalid(
            FORMAT,
            0,
            "expected one 32 or 48 pixel BGRA cursor",
        ));
    }
    let mut planes = Planes::blank(side as u16, side as u16, hot[0].into(), hot[1].into());
    // The alpha plane contains the full antialiased edge. DIB rows are bottom up.
    for (src, dst) in bytes[OFFSET..OFFSET + pixels]
        .chunks_exact(side * 4)
        .rev()
        .zip(planes.color.chunks_exact_mut(side * 4))
    {
        for (&[b, g, r, a], pixel) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<4>().0)
        {
            *pixel = [r, g, b, a];
        }
    }
    Ok(planes)
}

#[cfg(test)]
mod tests;
