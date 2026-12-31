//! Keep the same page coordinates as the GPU without reserving the pixels of
//! every future frame. One block matches a native placement's 16 × 8 grid.
use crate::{GAME_ATLAS_PAGE_BYTES, GAME_ATLAS_SIDE};

const SIDE: usize = GAME_ATLAS_SIDE as usize;
const WIDTH: usize = 16;
const HEIGHT: usize = 8;
const COLUMNS: usize = SIDE / WIDTH;
const BLOCKS: usize = COLUMNS * (SIDE / HEIGHT);
type Block = [[u8; WIDTH * 4]; HEIGHT];

#[derive(Default)]
pub struct CanvasAtlas {
    blocks: Vec<Option<Box<Block>>>,
    // The terrain lookup table is read as two contiguous rows by the mesh.
    directory: Vec<u8>,
    occupied: usize,
}

impl CanvasAtlas {
    pub(super) fn new(pages: u32) -> Self {
        let mut atlas = Self::default();
        atlas.grow(pages);
        atlas
    }

    pub(super) fn grow(&mut self, pages: u32) {
        self.directory.resize(SIDE * 2 * 4, 0);
        let count = pages as usize * BLOCKS;
        self.blocks.reserve_exact(count - self.blocks.len());
        self.blocks.resize_with(count, || None);
    }

    pub fn pages(&self) -> u32 {
        (self.blocks.len() / BLOCKS) as u32
    }

    pub(super) fn resident_bytes(&self) -> usize {
        self.blocks.capacity() * size_of::<Option<Box<Block>>>()
            + self.occupied * size_of::<Block>()
            + self.directory.capacity()
    }

    /// Evicted native frames occupy whole blocks in two adjacent layers.
    pub(super) fn release(
        &mut self,
        page: u32,
        origin: [u32; 2],
        size: [u32; 2],
    ) -> Result<(), String> {
        let [left, top] = origin.map(|v| v as usize);
        let [width, height] = size.map(|v| v as usize);
        if page < crate::GAME_ATLAS_PAGES
            || page >= self.pages().saturating_sub(1)
            || !page.is_multiple_of(2)
            || size.contains(&0)
            || !left.is_multiple_of(WIDTH)
            || !width.is_multiple_of(WIDTH)
            || !top.is_multiple_of(HEIGHT)
            || !height.is_multiple_of(HEIGHT)
            || left.saturating_add(width) > SIDE
            || top.saturating_add(height) > SIDE
        {
            return Err("Invalid Canvas frame bounds".into());
        }
        for layer in [page, page + 1] {
            for y in top / HEIGHT..(top + height) / HEIGHT {
                let start = layer as usize * BLOCKS + y * COLUMNS + left / WIDTH;
                for block in &mut self.blocks[start..start + width / WIDTH] {
                    self.occupied -= usize::from(block.take().is_some());
                }
            }
        }
        Ok(())
    }

    /// The caller validates both rectangles before any writes. Skip zero
    /// blocks, including blank mask planes. A replacement can also clear an
    /// old block, even when only some of its rows belong to this upload.
    pub(super) fn write(
        &mut self,
        page: u32,
        origin: [u32; 2],
        size: [u32; 2],
        pixels: &[u8],
        stride: usize,
    ) {
        let [left, top] = origin.map(|v| v as usize);
        let [width, height] = size.map(|v| v as usize);
        let (right, bottom) = (left + width, top + height);
        let base = page as usize * BLOCKS;
        for row in top / HEIGHT..bottom.div_ceil(HEIGHT) {
            let y0 = (row * HEIGHT).max(top);
            let y1 = ((row + 1) * HEIGHT).min(bottom);
            for column in left / WIDTH..right.div_ceil(WIDTH) {
                let x0 = (column * WIDTH).max(left);
                let x1 = ((column + 1) * WIDTH).min(right);
                let slot = &mut self.blocks[base + row * COLUMNS + column];
                let offset = (x0 % WIDTH) * 4;
                let bytes = (x1 - x0) * 4;
                let replacing = slot.is_some();
                for y in y0..y1 {
                    let start = ((y - top) * stride + x0 - left) * 4;
                    let data = &pixels[start..start + bytes];
                    if page == 0 && y < 2 {
                        let at = (y * SIDE + x0) * 4;
                        self.directory[at..at + bytes].copy_from_slice(data);
                    }
                    if slot.is_none() && data.iter().all(|&b| b == 0) {
                        continue;
                    }
                    let block = slot.get_or_insert_with(|| {
                        self.occupied += 1;
                        Box::new([[0; WIDTH * 4]; HEIGHT])
                    });
                    block[y % HEIGHT][offset..offset + bytes].copy_from_slice(data);
                }
                if replacing
                    && slot
                        .as_ref()
                        .is_some_and(|b| b.as_flattened().iter().all(|&v| v == 0))
                {
                    *slot = None;
                    self.occupied -= 1;
                }
            }
        }
    }

    #[inline]
    pub fn texel(&self, page: u32, x: usize, y: usize) -> [u8; 4] {
        if page >= self.pages() || x >= SIDE || y >= SIDE {
            return [0; 4];
        }
        let index = page as usize * BLOCKS + y / HEIGHT * COLUMNS + x / WIDTH;
        let Some(block) = &self.blocks[index] else {
            return [0; 4];
        };
        let row = &block[y % HEIGHT];
        let at = x % WIDTH * 4;
        [row[at], row[at + 1], row[at + 2], row[at + 3]]
    }

    /// Only the legacy single-unit preview needs a flat ImageData page.
    pub(in crate::game_renderer) fn page(&self, page: u32) -> Result<Vec<u8>, String> {
        if page >= self.pages() {
            return Err("Game atlas is not uploaded".into());
        }
        let mut pixels = vec![0; GAME_ATLAS_PAGE_BYTES];
        let start = page as usize * BLOCKS;
        for (i, block) in self.blocks[start..start + BLOCKS].iter().enumerate() {
            let Some(block) = block else { continue };
            let x = i % COLUMNS * WIDTH;
            let y = i / COLUMNS * HEIGHT;
            for (dy, row) in block.iter().enumerate() {
                let at = ((y + dy) * SIDE + x) * 4;
                pixels[at..at + row.len()].copy_from_slice(row);
            }
        }
        Ok(pixels)
    }

    pub(in crate::game_renderer) fn from_pixels(pixels: &[u8]) -> Result<Self, String> {
        let pages = crate::atlas_pages(pixels.len()).ok_or("Invalid game atlas size")?;
        let mut atlas = Self::new(pages);
        for (page, data) in pixels.chunks_exact(GAME_ATLAS_PAGE_BYTES).enumerate() {
            atlas.write(page as u32, [0; 2], [GAME_ATLAS_SIDE; 2], data, SIDE);
        }
        Ok(atlas)
    }
}

pub(crate) trait Pixels {
    fn directory(&self) -> &[u8];
    fn valid(&self) -> bool;
    fn sample(&self, page: u32, x: usize, y: usize) -> [u8; 4];
}

impl Pixels for CanvasAtlas {
    fn directory(&self) -> &[u8] {
        &self.directory
    }
    fn valid(&self) -> bool {
        self.pages() != 0
    }
    fn sample(&self, page: u32, x: usize, y: usize) -> [u8; 4] {
        self.texel(page, x, y)
    }
}

// Pixel-reference tests use ordinary flat RGBA fixtures.
#[cfg(test)]
impl<T: AsRef<[u8]> + ?Sized> Pixels for T {
    fn directory(&self) -> &[u8] {
        self.as_ref()
    }
    fn valid(&self) -> bool {
        crate::atlas_pages(self.as_ref().len()).is_some()
    }
    fn sample(&self, page: u32, x: usize, y: usize) -> [u8; 4] {
        let pixels = self.as_ref();
        if page as usize >= pixels.len() / GAME_ATLAS_PAGE_BYTES {
            return [0; 4];
        }
        let at = page as usize * GAME_ATLAS_PAGE_BYTES + (y * SIDE + x) * 4;
        pixels[at..at + 4].try_into().unwrap()
    }
}

/// Only one page of scratch is live, even when the atlas grows to 64 layers.
pub(in crate::game_renderer) struct Upload {
    atlas: CanvasAtlas,
    scratch: Vec<u8>,
    filled: u32,
    next: u32,
    pub(super) batches: bool,
}

impl Upload {
    pub(super) fn new(pages: u32, filled: u32) -> Self {
        Self {
            atlas: CanvasAtlas::new(pages),
            scratch: Vec::new(),
            filled,
            next: 0,
            batches: false,
        }
    }

    pub(super) fn buffer(&mut self, layer: u32) -> Result<&mut [u8], String> {
        if !self.scratch.is_empty()
            || (!self.batches && (layer != self.next || layer >= self.filled))
        {
            return Err("Game atlas pages must arrive in order".into());
        }
        self.next = layer;
        self.scratch.resize(GAME_ATLAS_PAGE_BYTES, 0);
        Ok(&mut self.scratch)
    }

    pub(super) fn commit(&mut self, layer: u32) -> Result<(), String> {
        if self.scratch.is_empty() || self.next != layer {
            return Err("Game atlas page was not filled in order".into());
        }
        // In batch mode all rectangles are already installed below row one.
        let rows = if self.batches { 2 } else { GAME_ATLAS_SIDE };
        self.atlas
            .write(layer, [0; 2], [GAME_ATLAS_SIDE, rows], &self.scratch, SIDE);
        self.scratch.clear();
        self.next += 1;
        Ok(())
    }

    pub(super) fn write_source(
        &mut self,
        colour: &[u8],
        mask: Option<&[u8]>,
        copies: &[super::AtlasSourceCopy],
    ) -> Result<(), String> {
        if !self.batches || self.next != 0 || !self.scratch.is_empty() {
            return Err("Source copies must precede atlas headers".into());
        }
        for copy in copies {
            let [x, y] = copy.source.map(usize::from);
            let start = (y * SIDE + x) * 4;
            for (layer, pixels) in [(Some(copy.colour), Some(colour)), (copy.mask, mask)] {
                if let (Some(layer), Some(pixels)) = (layer, pixels) {
                    self.atlas.write(
                        u32::from(layer),
                        copy.destination.map(u32::from),
                        copy.size.map(u32::from),
                        &pixels[start..],
                        SIDE,
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<CanvasAtlas, String> {
        if !self.scratch.is_empty() || (!self.batches && self.next != self.filled) {
            return Err("Incomplete Canvas atlas".into());
        }
        Ok(self.atlas)
    }
}
