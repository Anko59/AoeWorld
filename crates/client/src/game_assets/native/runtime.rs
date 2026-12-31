//! Apply ready visible cells, then return bounded requests for the next turn.
use super::*;
use aoe_assets::catalog::packing::residency::{GUTTER, tile_size};

pub(crate) struct Request {
    index: u16,
    chunk: FrameChunk,
    verified: bool,
    completed: Rc<RefCell<Vec<(u16, Result<Vec<u8>, JsValue>)>>>,
}
impl Request {
    pub(crate) fn spawn(self) {
        wasm_bindgen_futures::spawn_local(async move {
            let result = fetch_chunk(
                &self.chunk.file,
                self.chunk.bytes,
                &self.chunk.hash,
                self.verified,
            )
            .await
            .map(|value| value.to_vec());
            self.completed.borrow_mut().push((self.index, result));
        });
    }
}
fn address(p: Placement) -> AtlasAddress {
    let side = GAME_ATLAS_SIDE as f32;
    AtlasAddress {
        page: u32::from(p.page),
        uv: [
            f32::from(p.x) / side,
            f32::from(p.y) / side,
            f32::from(p.width) / side,
            f32::from(p.height) / side,
        ],
    }
}
impl NativeFrames {
    pub(crate) fn update(
        &mut self,
        required: &[u32],
        prefetch: &[u32],
        keep: &[u32],
        art: &mut GameArt,
        renderer: &mut aoe_rendering::GameRenderer,
    ) -> Result<(bool, Vec<Request>), JsValue> {
        if self.failed {
            return Ok((false, Vec::new()));
        }
        let mut update = |renderer: &mut aoe_rendering::GameRenderer| {
            self.update_ready(required, prefetch, keep, art, renderer)
        };
        let result = renderer
            .atlas_updates_ready()
            .map_err(error)
            .and_then(|ready| {
                if ready {
                    renderer.with_game_atlas_updates(update)
                } else {
                    // Keep fetching and protecting visible frames while the draw
                    // queue retires, without opening a driver-validation batch.
                    update(renderer)
                }
            });
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    #[inline(never)]
    fn update_ready(
        &mut self,
        required: &[u32],
        prefetch: &[u32],
        keep: &[u32],
        art: &mut GameArt,
        renderer: &mut aoe_rendering::GameRenderer,
    ) -> Result<(bool, Vec<Request>), JsValue> {
        let completed = std::mem::take(&mut *self.completed.borrow_mut());
        for (index, bytes) in completed {
            match bytes {
                Ok(bytes) => self.accept(index, bytes)?,
                Err(_) => {
                    if !self.finish_request(index) {
                        return Err(error("Unexpected native chunk response"));
                    }
                    self.retries[index as usize].fail(retry::now());
                }
            }
        }
        if art.resident.len() != self.cells.len() {
            return Err(error("Native residency inventory changed"));
        }
        // The ground's colours stream like pictures about to come into view.
        let mut pending = self.ground.wanted(art).peekable();
        let ahead = pending
            .peek()
            .is_some()
            .then(|| prefetch.iter().copied().chain(pending).collect::<Vec<_>>());
        let prefetch = ahead.as_deref().unwrap_or(prefetch);
        self.retain_demand(required.iter().chain(prefetch).chain(keep).copied())?;
        let keys: Vec<_> = required
            .iter()
            .chain(keep)
            .map(|&id| u64::from(id))
            .collect();
        let mut changed = self.forget_lost_cells(renderer.atlas_restorations(), art);
        self.cache.begin_frame(&keys);
        let mut uploads = 0;
        let mut uploaded_bytes = 0;
        if renderer.atlas_updates_ready().map_err(error)? {
            // WebGPU also grows for cells that keep coming back; WebGL2 and
            // Canvas only when what is in view does not fit.
            let gpu = matches!(renderer, aoe_rendering::GameRenderer::WebGpu(_));
            let now = retry::now();
            for (id, current) in required
                .iter()
                .map(|&id| (id, true))
                .chain(prefetch.iter().map(|&id| (id, false)))
            {
                // Readiness can cross the WASM boundary to the browser
                // clock. Resident cells need no submission or driver call.
                // retain_demand has checked every ID. Only admission
                // publishes this entry and every eviction takes it.
                if art.resident[id as usize - 1].is_some() {
                    continue;
                }
                let cell = *self.cell(id)?;
                let [width, height] = tile_size(cell.size).map_err(error)?;
                let bytes = usize::from(width) * usize::from(height) * 8;
                if uploads >= 16 || (uploads > 0 && uploaded_bytes + bytes > 8 * 1024 * 1024) {
                    break;
                }
                if self.encoded[cell.location.chunk as usize].is_none() {
                    continue;
                }
                if !renderer.atlas_updates_ready().map_err(error)? {
                    break;
                }
                let previous_layers = self.cache.layer_count();
                let can_grow = renderer.atlas_growth_ready().map_err(error)?;
                // The second expansion also needs evidence of repeated
                // visible reloads. A pan alone won't spend the last 128 MiB.
                let watch = gpu && matches!(previous_layers, 16 | 24);
                if watch && current && self.reuse.visible(id, bytes, now) && can_grow {
                    self.cache.grow();
                }
                let reserved = self
                    .cache
                    .reserve(u64::from(id), cell.size, current, can_grow)
                    .map_err(error)?;
                for evicted in reserved.evicted {
                    if watch {
                        self.reuse.evict(evicted as u32, now);
                    }
                    if let Some(address) = art.resident[evicted as usize - 1].take() {
                        art.pick_masks.evict(address);
                        if matches!(renderer, aoe_rendering::GameRenderer::Canvas { .. }) {
                            let old = self.cell(evicted as u32)?;
                            let size = tile_size(old.size).map_err(error)?;
                            let origin = [address.uv[0], address.uv[1]]
                                .map(|v| (v * GAME_ATLAS_SIDE as f32) as u32 - u32::from(GUTTER));
                            renderer
                                .release_game_atlas_pair(address.page, origin, size.map(u32::from))
                                .map_err(error)?;
                        }
                    }
                    changed = true;
                }
                let Some(p) = reserved.placement else {
                    continue;
                };
                if self.cache.layer_count() != previous_layers {
                    self.reuse = Default::default();
                    renderer
                        .grow_game_atlas(u32::from(self.cache.layer_count()))
                        .map_err(error)?;
                }
                // Admission precedes allocation/decompression, so pressure
                // cannot repeatedly decode cells that cannot be uploaded.
                let planes = self
                    .decode(id)?
                    .ok_or_else(|| error("Admitted native chunk disappeared"))?;
                self.ground.note(id, &planes[0]);
                let (pixels, has_shadow) = pixels::compose(&planes, p, cell.owned, cell.team)?;
                // The colour plane is the drawn body: mask its frame rect
                // (inside the padded tile) for pixel-accurate picking.
                art.pick_masks.note_tile(
                    [
                        u32::from(p.page),
                        u32::from(p.x),
                        u32::from(p.y),
                        u32::from(p.width),
                        u32::from(p.height),
                    ],
                    &pixels[0],
                    u32::from(width),
                    [u32::from(GUTTER); 2],
                );
                for (layer, pixels) in [p.page, p.page + 1].into_iter().zip(&pixels) {
                    renderer
                        .update_game_atlas(
                            u32::from(layer),
                            [u32::from(p.x - GUTTER), u32::from(p.y - GUTTER)],
                            [u32::from(width), u32::from(height)],
                            pixels,
                        )
                        .map_err(error)?;
                }
                art.resident[id as usize - 1] = Some(address(p));
                art.set_resident_shadow(id, has_shadow);
                changed = true;
                uploads += 1;
                uploaded_bytes += bytes;
            }
        }
        self.directory_pending = false;
        if art
            .terrain_topology
            .iter()
            .any(|t| matches!(t, Some(aoe_rendering::TerrainTopology::Dds { .. })))
        {
            let rows = aoe_rendering::terrain_directory_rows(art).map_err(error)?;
            if rows != self.directory {
                self.directory_pending = true;
                if renderer.atlas_updates_ready().map_err(error)? {
                    renderer
                        .update_game_atlas(0, [0, 0], [2048, 2], &rows)
                        .map_err(error)?;
                    self.directory = rows;
                    self.directory_pending = false;
                    changed = true;
                }
            }
        }
        let missing: Vec<_> = required
            .iter()
            .chain(prefetch)
            .copied()
            .filter(|&id| art.resident[id as usize - 1].is_none())
            .collect();
        if !renderer.atlas_updates_ready().map_err(error)?
            && (self.directory_pending
                || missing.iter().any(|&id| {
                    let chunk = self.cells[id as usize - 1].location.chunk;
                    self.encoded[chunk as usize].is_some()
                }))
        {
            renderer.prioritize_atlas_updates();
        }
        let requests = self
            .requests(&missing)?
            .into_iter()
            .map(|index| Request {
                index,
                chunk: self.chunks[index as usize].clone(),
                verified: self.retries[index as usize].verified,
                completed: self.completed.clone(),
            })
            .collect();
        Ok((changed, requests))
    }

    /// A graphics context that was lost comes back with blank streamed layers.
    /// Nothing kept a second copy of them, so every cell is fetched, or decoded
    /// from the chunks at hand, once more. Nothing is drawn until those in view are back.
    fn forget_lost_cells(&mut self, restorations: u32, art: &mut GameArt) -> bool {
        if self.restorations == restorations {
            return false;
        }
        self.restorations = restorations;
        self.cache.clear();
        self.reuse = Default::default();
        for address in art.resident.iter_mut().filter_map(Option::take) {
            art.pick_masks.evict(address);
        }
        true
    }

    pub(crate) fn pin_presented(&mut self, frames: &[u32]) {
        self.cache
            .protect(&frames.iter().map(|&id| u64::from(id)).collect::<Vec<_>>());
    }
}
