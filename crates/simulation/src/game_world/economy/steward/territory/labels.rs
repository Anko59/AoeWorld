//! A clipped component's label is its first cell's index plus one. Most
//! groups of 32 cells have only one component interspersed with barriers or
//! ground outside the office. Keep its exact label and one membership bit
//! per cell. Only mixed groups need a label per cell.
use super::STEWARD_RULES;

const SIDE: usize = 2 * STEWARD_RULES.radius_tiles as usize + 1;
const AREA: usize = SIDE * SIDE;
const WIDTH: usize = u32::BITS as usize;
// Codes through AREA are labels, the rest index the mixed groups. Reserve
// one further label for the isolated cells in the territory test fixture.
const MIXED: u16 = (AREA + 2) as u16;
const _: () = assert!(AREA + 2 + AREA.div_ceil(WIDTH) <= u16::MAX as usize);

#[derive(Debug)]
pub(super) struct Labels {
    codes: Box<[u16]>,
    masks: Box<[u32]>,
    mixed: Box<[[u16; WIDTH]]>,
}

impl Labels {
    pub(super) fn pack(labels: &[u32]) -> Self {
        assert!(labels.len() <= AREA);
        let count = labels.len().div_ceil(WIDTH);
        let mut codes = Vec::with_capacity(count);
        let mut masks = Vec::with_capacity(count);
        let mut mixed = Vec::new();
        for group in labels.chunks(WIDTH) {
            let mut code = 0;
            let mut mask = 0;
            for (at, &label) in group.iter().enumerate() {
                if label == 0 {
                    continue;
                }
                debug_assert!(label < u32::from(MIXED));
                if code != 0 && code != label as u16 {
                    code = MIXED + mixed.len() as u16;
                    let mut row = [0; WIDTH];
                    for (to, &from) in row.iter_mut().zip(group) {
                        *to = from as u16;
                    }
                    mixed.push(row);
                    break;
                }
                code = label as u16;
                mask |= 1 << at;
            }
            codes.push(code);
            masks.push(mask);
        }
        Self {
            codes: codes.into_boxed_slice(),
            masks: masks.into_boxed_slice(),
            mixed: mixed.into_boxed_slice(),
        }
    }

    pub(super) fn get(&self, slot: usize) -> u32 {
        let (group, bit) = (slot / WIDTH, slot % WIDTH);
        let code = self.codes[group];
        if code >= MIXED {
            u32::from(self.mixed[usize::from(code - MIXED)][bit])
        } else if self.masks[group] & (1 << bit) != 0 {
            u32::from(code)
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests;

impl Labels {
    pub(super) fn storage_bytes(&self) -> usize {
        std::mem::size_of_val(&*self.codes)
            + std::mem::size_of_val(&*self.masks)
            + std::mem::size_of_val(&*self.mixed)
    }
}
