//! The mean colour of each ground sheet, read off its smallest picture as it
//! streams in, so that the far view paints the land the close view draws.
//! Told to the page once per loaded pack.
use super::*;

#[wasm_bindgen(inline_js = "export function ground_colours(rows) { \
    const colours = {}; \
    for (let at = 0; at < rows.length; at += 4) colours[rows[at]] = Array.from(rows.slice(at + 1, at + 4)); \
    window.aoeGroundColours = colours; \
    window.dispatchEvent(new Event('aoe-ground-colours')); }")]
extern "C" {
    fn ground_colours(rows: &[u8]);
}

#[derive(Default)]
pub(super) struct Colours {
    /// Sheets still to be read, with their pictures' streams; `None` before
    /// the art was asked.
    wanted: Option<Vec<(u8, u32)>>,
    /// Four bytes a sheet: its number and its colour.
    found: Vec<u8>,
}

impl Colours {
    /// The pictures to stream besides those in view.
    pub(super) fn wanted(&mut self, art: &GameArt) -> impl Iterator<Item = u32> {
        self.wanted
            .get_or_insert_with(|| aoe_rendering::ground_colour_streams(art))
            .iter()
            .map(|&(_, stream)| stream)
    }

    /// Takes the colour of a decoded picture that a sheet waits for.
    pub(super) fn note(&mut self, stream: u32, rgba: &[u8]) {
        let Some(wanted) = &mut self.wanted else {
            return;
        };
        let waiting = wanted.len();
        wanted.retain(|&(sheet, id)| {
            if id != stream {
                return true;
            }
            self.found.push(sheet);
            self.found.extend(mean(rgba));
            false
        });
        if wanted.is_empty() && waiting != 0 {
            ground_colours(&self.found);
        }
    }
}

/// The mean of the pixels that show anything.
pub(super) fn mean(rgba: &[u8]) -> [u8; 3] {
    let (mut sum, mut count) = ([0_u32; 3], 0_u32);
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] != 0 {
            count += 1;
            for (sum, &channel) in sum.iter_mut().zip(pixel) {
                *sum += u32::from(channel);
            }
        }
    }
    sum.map(|sum| ((sum + count / 2) / count.max(1)) as u8)
}
