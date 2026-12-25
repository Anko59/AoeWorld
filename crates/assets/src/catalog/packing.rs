//! Pure, bounded startup placement for the five-page gameplay atlas.
//!
//! This module allocates only owned placement metadata, never pixel storage.
//! The caller owns exactly `ATLAS_BYTES` RGBA8 bytes in page-major order and
//! initializes `WHITE_TEXEL` to opaque white. Nearest filtering, no mipmaps.
//! Frames/masks/anchors remain in semantic input order; page IDs are runtime
//! addresses, not source-manifest page IDs. No painter-order regrouping.

use std::fmt;
mod dense;
pub mod residency;

pub const PAGE_SIDE: u16 = 2048;
pub const PAGE_COUNT: usize = 5;
pub const PAGE_BYTES: usize = PAGE_SIDE as usize * PAGE_SIDE as usize * 4;
pub const ATLAS_BYTES: usize = PAGE_COUNT * PAGE_BYTES; // 83,886,080 bytes.
pub const MAX_SELECTED_FRAMES: usize = 5120;
/// A guard against broken input, not a format limit: frame indices are 32-bit.
pub const MAX_LOGICAL_FRAMES: usize = 524_288;
/// Bound logical placement metadata independently of resident GPU storage.
pub const MAX_LOGICAL_PAGES: usize = 256;
pub const MAX_FRAME_EXTENT: u16 = PAGE_SIDE - 4;
// Rows and columns 0–1 stay unallocated on every page. The renderer stores its
// terrain frame directory in rows 0–1 of page 0; never place frames there.
const START: u16 = 2;
const GAP: u16 = 1;

/// Terrain and team-masked objects retain their page domains. Unowned art can
/// also use spare terrain space; it never needs an aligned player-mask page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AtlasDomain {
    Terrain,
    Objects,
    Shared,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameExtent {
    pub domain: AtlasDomain,
    pub width: u16,
    pub height: u16,
}

/// Pixel rectangle, excluding gutters. All fields use runtime pixel addresses.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Placement {
    pub page: u16,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// Explicit address for solid/grid/ring sprites. All pages reserve the origin;
/// only this page needs a white texel unless the caller explicitly uses others.
pub const WHITE_TEXEL: Placement = Placement {
    page: 2,
    x: 0,
    y: 0,
    width: 1,
    height: 1,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackingError {
    InvalidPageBudget,
    TooManyFrames {
        count: usize,
        limit: usize,
    },
    ZeroExtent {
        index: usize,
    },
    OversizedExtent {
        index: usize,
        width: u16,
        height: u16,
    },
    DomainOverflow {
        index: usize,
        domain: AtlasDomain,
    },
}

impl fmt::Display for PackingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPageBudget => write!(f, "invalid logical atlas page budget"),
            Self::TooManyFrames { count, limit } => {
                write!(f, "selected frame count {count} exceeds {limit}")
            }
            Self::ZeroExtent { index } => write!(f, "frame {index} has a zero extent"),
            Self::OversizedExtent {
                index,
                width,
                height,
            } => write!(
                f,
                "frame {index} extent {width}x{height} exceeds {MAX_FRAME_EXTENT}"
            ),
            Self::DomainOverflow { index, domain } => {
                write!(f, "frame {index} overflows the {domain:?} atlas domain")
            }
        }
    }
}

impl std::error::Error for PackingError {}

/// Count is checked first, then every extent in semantic order, before any
/// output allocation or sorting. Empty input is valid and allocates no pixels.
/// Returns exactly one placement per input, at its original semantic index.
/// Packing failure is atomic: no partial placements escape the helper.
pub fn pack_frames(frames: &[FrameExtent]) -> Result<Vec<Placement>, PackingError> {
    pack_with_allocator_and_pages(frames, 2, PAGE_COUNT - 2, MAX_SELECTED_FRAMES, |count| {
        vec![Placement::default(); count]
    })
}

/// Pack metadata into a bounded logical atlas; this does not allocate pixels or
/// imply that any of these pages are resident. Terrain and objects reserve
/// distinct page ranges, and shared frames can borrow either range.
pub fn pack_frames_with_pages(
    frames: &[FrameExtent],
    terrain_pages: usize,
    object_pages: usize,
) -> Result<Vec<Placement>, PackingError> {
    pack_with_allocator_and_pages(
        frames,
        terrain_pages,
        object_pages,
        MAX_LOGICAL_FRAMES,
        |count| vec![Placement::default(); count],
    )
}

/// Runtime addresses: base colour pages 0–4 and masks 5–7; additional
/// object colour/mask pairs follow at 8/9, 10/11, up to 62/63. Allocation
/// grows to the selected inventory, independent of the logical 256-page tool.
pub fn pack_resident_frames(frames: &[FrameExtent]) -> Result<Vec<Placement>, PackingError> {
    validate(frames, MAX_LOGICAL_FRAMES)?;
    let mut failure = PackingError::InvalidPageBudget;
    for pages in 3..=31 {
        match pack_frames_with_pages(frames, 2, pages) {
            Ok(mut placements) => {
                for placed in &mut placements {
                    if placed.page >= 5 {
                        placed.page = 8 + (placed.page - 5) * 2;
                    }
                }
                return Ok(placements);
            }
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

// Private allocation seam lets native tests prove validation precedes metadata
// allocation, without a global allocator or unsafe instrumentation.
#[cfg(test)]
fn pack_with_allocator(
    frames: &[FrameExtent],
    allocate: impl FnOnce(usize) -> Vec<Placement>,
) -> Result<Vec<Placement>, PackingError> {
    pack_with_allocator_and_pages(frames, 2, PAGE_COUNT - 2, MAX_SELECTED_FRAMES, allocate)
}

fn pack_with_allocator_and_pages(
    frames: &[FrameExtent],
    terrain_pages: usize,
    object_pages: usize,
    frame_limit: usize,
    allocate: impl FnOnce(usize) -> Vec<Placement>,
) -> Result<Vec<Placement>, PackingError> {
    let page_count = terrain_pages
        .checked_add(object_pages)
        .filter(|&count| terrain_pages > 0 && object_pages > 0 && count <= MAX_LOGICAL_PAGES)
        .ok_or(PackingError::InvalidPageBudget)?;
    validate(frames, frame_limit)?;
    let mut placements = allocate(frames.len());
    // At most 512 KiB of indices, allocated on the heap for WASM stack safety.
    // In-place sorting avoids quadratic startup comparisons.
    let mut indices = vec![0_u32; frames.len()];
    for (index, slot) in indices[..frames.len()].iter_mut().enumerate() {
        *slot = index as u32;
    }
    order_indices(frames, &mut indices[..frames.len()], || {});
    let mut cursors: Vec<Page> = (0..page_count).map(|_| Page::new()).collect();
    for &index in &indices[..frames.len()] {
        let index = index as usize;
        let frame = frames[index];
        let (pages, spare) = match frame.domain {
            AtlasDomain::Terrain => (0..terrain_pages, 0..0),
            AtlasDomain::Objects => (terrain_pages..page_count, 0..0),
            AtlasDomain::Shared => (terrain_pages..page_count, 0..terrain_pages),
        };
        let mut placed = false;
        for page in pages.chain(spare) {
            if let Some((x, y)) = cursors[page].place(frame.width, frame.height) {
                placements[index] = Placement {
                    page: page as u16,
                    x,
                    y,
                    width: frame.width,
                    height: frame.height,
                };
                placed = true;
                break;
            }
        }
        if !placed {
            // Shelf holes can contain enough area but no sufficiently tall
            // rectangle. Retry the same bounded pages with maximal free regions.
            dense::pack(
                frames,
                &indices[..frames.len()],
                &mut placements,
                terrain_pages,
                page_count,
            )?;
            break;
        }
    }
    Ok(placements)
}

fn order_indices(frames: &[FrameExtent], indices: &mut [u32], mut compared: impl FnMut()) {
    indices.sort_unstable_by(|&a, &b| {
        compared();
        let (a, b) = (a as usize, b as usize);
        if a == b {
            std::cmp::Ordering::Equal
        } else if precedes(frames, a, b) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    });
}

fn validate(frames: &[FrameExtent], limit: usize) -> Result<(), PackingError> {
    if frames.len() > limit {
        return Err(PackingError::TooManyFrames {
            count: frames.len(),
            limit,
        });
    }
    for (index, frame) in frames.iter().enumerate() {
        if frame.width == 0 || frame.height == 0 {
            return Err(PackingError::ZeroExtent { index });
        }
        if frame.width > MAX_FRAME_EXTENT || frame.height > MAX_FRAME_EXTENT {
            return Err(PackingError::OversizedExtent {
                index,
                width: frame.width,
                height: frame.height,
            });
        }
    }
    Ok(())
}

fn precedes(frames: &[FrameExtent], a: usize, b: usize) -> bool {
    let (a_frame, b_frame) = (frames[a], frames[b]);
    // Reserve terrain and team-mask domains before unowned art borrows holes.
    if a_frame.domain != b_frame.domain {
        return (a_frame.domain as u8) < b_frame.domain as u8;
    }
    a_frame.height > b_frame.height
        || (a_frame.height == b_frame.height && a_frame.width > b_frame.width)
        || (a_frame.height == b_frame.height && a_frame.width == b_frame.width && a < b)
}

struct Page {
    active: Cursor,
    shelves: Vec<Cursor>,
}

impl Page {
    fn new() -> Self {
        Self {
            active: Cursor::new(),
            shelves: Vec::new(),
        }
    }

    fn place(&mut self, width: u16, height: u16) -> Option<(u16, u16)> {
        // Height-sorted input can fill the remaining width of older, taller
        // rows. A single cursor discarded these holes whenever it wrapped.
        // At most 1022 rows fit on a page: < 6 KiB of live row metadata per
        // page, no additional colour/mask pages or decoded pixel buffers.
        for shelf in &mut self.shelves {
            if height <= shelf.row_height
                && u32::from(shelf.x) + u32::from(width) + u32::from(GAP) < u32::from(PAGE_SIDE)
            {
                let origin = (shelf.x, shelf.y);
                shelf.x += width + GAP;
                return Some(origin);
            }
        }
        let previous = self.active;
        let origin = self.active.place(width, height)?;
        if self.active.y != previous.y && previous.row_height != 0 {
            self.shelves.push(previous);
        }
        Some(origin)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Cursor {
    x: u16,
    y: u16,
    row_height: u16,
}

impl Cursor {
    const fn new() -> Self {
        Self {
            x: START,
            y: START,
            row_height: 0,
        }
    }

    // Called only with validated extents. Arithmetic uses u32 even for failed
    // trials: near-bottom wrapping can exceed PAGE_SIDE but cannot overflow.
    fn place(&mut self, width: u16, height: u16) -> Option<(u16, u16)> {
        let (mut x, mut y, mut row_height) = (
            u32::from(self.x),
            u32::from(self.y),
            u32::from(self.row_height),
        );
        let (width, height) = (u32::from(width), u32::from(height));
        let (gap, side) = (u32::from(GAP), u32::from(PAGE_SIDE));
        if x + width + gap >= side {
            x = u32::from(START);
            y += row_height + gap;
            row_height = 0;
        }
        if x + width + gap >= side || y + height + gap >= side {
            return None; // Do not commit a failed row wrap.
        }
        *self = Self {
            x: (x + width + gap) as u16,
            y: y as u16,
            row_height: row_height.max(height) as u16,
        };
        Some((x as u16, y as u16))
    }
}

#[cfg(test)]
mod tests;
