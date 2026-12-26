//! An office field needs eight independent edge bits. A blocked cell and
//! an isolated open cell both have no edges, but only the latter can seed
//! a walk. Keep this distinction in a separate bitmap so the cost wave
//! reads a single byte for all eight directions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Masks {
    pub(super) steps: Box<[u8]>,
    isolated: Box<[u64]>,
}

impl Masks {
    pub(super) fn pack(cells: Vec<Option<u8>>) -> Self {
        let mut isolated = vec![0; cells.len().div_ceil(64)].into_boxed_slice();
        let steps = cells
            .into_iter()
            .enumerate()
            .map(|(slot, cell)| {
                if cell == Some(0) {
                    isolated[slot / 64] |= 1 << (slot % 64);
                }
                cell.unwrap_or_default()
            })
            .collect();
        Self { steps, isolated }
    }

    pub(super) fn storage_bytes(&self) -> usize {
        self.steps.len() + std::mem::size_of_val(&*self.isolated)
    }

    #[inline]
    pub(super) fn get(&self, slot: usize) -> Option<u8> {
        let mask = self.steps[slot];
        (mask != 0 || self.isolated[slot / 64] & (1 << (slot % 64)) != 0).then_some(mask)
    }

    pub(super) fn set(&mut self, slot: usize, cell: Option<u8>) {
        self.steps[slot] = cell.unwrap_or_default();
        let word = &mut self.isolated[slot / 64];
        let bit = 1 << (slot % 64);
        if cell == Some(0) {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }

    /// Compare complete machine words of masks and isolation flags.
    /// An unchanged block needs no per-cell work during a repair.
    pub(super) fn changes<'a>(&'a self, old: &'a Self) -> impl Iterator<Item = usize> + 'a {
        self.steps
            .chunks(64)
            .zip(old.steps.chunks(64))
            .enumerate()
            .filter(move |(i, (a, b))| a != b || self.isolated[*i] != old.isolated[*i])
            .flat_map(move |(i, (a, _))| {
                let start = i * 64;
                (start..start + a.len()).filter(move |&slot| self.get(slot) != old.get(slot))
            })
    }
}
