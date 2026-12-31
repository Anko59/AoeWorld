//! WebGL2 middle tier sharing the WebGPU sprite ABI and depth normalization.
//! The parent must replace a context-bound canvas before Canvas 2D recovery.
use crate::web::{ContourStats, InstanceUpload, Sprite, normalize_depths_with_stats};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::HtmlCanvasElement;

const MAX_INSTANCE_BYTES: usize = 64 * 1024 * 1024;
const INSTANCE_BYTES: usize = std::mem::size_of::<Sprite>();
const _: () = assert!(INSTANCE_BYTES == 112);

// Local modules are copied by wasm-bindgen into pkg/snippets, served by the
// existing web static-file service. No wgpu GL feature or web-sys GL features.
#[wasm_bindgen(module = "/src/game_renderer/webgl/bridge.js")]
extern "C" {
    #[wasm_bindgen(js_name = AoeWebGl)]
    type GlBridge;
    #[wasm_bindgen(constructor, catch, js_class = AoeWebGl)]
    fn create(
        canvas: &HtmlCanvasElement,
        sources: &JsValue,
        draws: &JsValue,
        atlas: &JsValue,
    ) -> Result<GlBridge, JsValue>;
    #[wasm_bindgen(method, catch)]
    fn upload(
        this: &GlBridge,
        pixels: &[u8],
        memory: &JsValue,
        reserve: u32,
        white_until: u32,
    ) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    fn grow(this: &GlBridge, pages: u32) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch, js_name = beginPatches)]
    fn begin_patches(this: &GlBridge) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch, js_name = finishPatches)]
    fn finish_patches(this: &GlBridge) -> Result<(), JsValue>;
    #[wasm_bindgen(method, getter, js_name = atlasUpdatesReady)]
    fn atlas_updates_ready(this: &GlBridge) -> bool;
    #[wasm_bindgen(method, getter, js_name = frameBacklogged)]
    fn frame_backlogged(this: &GlBridge) -> bool;
    #[wasm_bindgen(method, js_name = prioritizeAtlasUpdates)]
    fn prioritize_atlas_updates(this: &GlBridge);
    #[wasm_bindgen(method, catch)]
    fn poll(this: &GlBridge) -> Result<bool, JsValue>;
    #[wasm_bindgen(method, catch)]
    fn patch(
        this: &GlBridge,
        page: u32,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    fn resize(this: &GlBridge, width: u32, height: u32) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    fn render(
        this: &GlBridge,
        instances: &[u8],
        contours: &[u8],
        world_count: usize,
        ground_start: usize,
        shadow_start: usize,
        shadow_end: usize,
        ground_end: usize,
        black: bool,
        effects: bool,
        hover: bool,
        start: usize,
        end: usize,
    ) -> Result<bool, JsValue>;
    #[wasm_bindgen(method)]
    fn dispose(this: &GlBridge);
    #[wasm_bindgen(method, getter, js_name = bufferBytes)]
    fn buffer_bytes(this: &GlBridge) -> usize;
    #[wasm_bindgen(method, getter, js_name = textureBytes)]
    fn texture_bytes(this: &GlBridge) -> usize;
    #[wasm_bindgen(method, getter, js_name = contextLostCount)]
    fn context_lost_count(this: &GlBridge) -> u32;
    #[wasm_bindgen(method, getter, js_name = contextRestoredCount)]
    fn context_restored_count(this: &GlBridge) -> u32;
}

#[wasm_bindgen(module = "/src/game_renderer/webgl/vertex.js")]
extern "C" {
    #[wasm_bindgen(js_name = terrainVertex)]
    fn terrain_vertex() -> JsValue;
}

#[wasm_bindgen(module = "/src/game_renderer/webgl/shaders.js")]
extern "C" {
    #[wasm_bindgen(js_name = terrainShaders)]
    fn terrain_shaders(vertex: &JsValue) -> JsValue;
}

#[wasm_bindgen(module = "/src/game_renderer/webgl/coverage.js")]
extern "C" {
    #[wasm_bindgen(js_name = coverageShaders)]
    fn coverage_shaders(sources: &JsValue) -> JsValue;
}

#[wasm_bindgen(module = "/src/game_renderer/webgl/instance_draws.js")]
extern "C" {
    #[wasm_bindgen(js_name = instanceDraws)]
    fn instance_draws() -> JsValue;
}

#[wasm_bindgen(module = "/src/game_renderer/webgl/atlas.js")]
extern "C" {
    #[wasm_bindgen(js_name = atlasStore)]
    fn atlas_store(side: u32) -> JsValue;
}

pub struct WebGlRenderer {
    bridge: GlBridge,
    /// The startup layers, kept to restore a lost context.
    source_atlas: Vec<u8>,
    /// Layers of streamed cells. Only the card holds their pixels.
    streamed: u32,
    stats: ContourStats,
    upload: InstanceUpload,
    pub(super) staging: Vec<Sprite>,
    pub(super) layer_sort: super::LayerSort,
    contours: Vec<Sprite>,
}

impl WebGlRenderer {
    /// Poll submitted work without waiting for an unfinished GPU fence.
    pub fn check_health(&self) -> Result<(), String> {
        self.bridge
            .poll()
            .map(|_| ())
            .map_err(|value| match value.dyn_ref::<js_sys::Error>() {
                Some(cause) => cause.message().into(),
                None => error(value),
            })
    }

    /// Check whether a new frame must wait for drawing already in the queue.
    pub fn frame_backlogged(&self) -> bool {
        self.bridge.frame_backlogged()
    }

    pub(super) fn begin_patches(&self) -> Result<(), String> {
        self.bridge.begin_patches().map_err(error)
    }

    pub(super) fn finish_patches(&self) -> Result<(), String> {
        self.bridge.finish_patches().map_err(error)
    }

    pub(super) fn atlas_updates_ready(&self) -> bool {
        self.bridge.atlas_updates_ready()
    }

    pub(super) fn prioritize_atlas_updates(&self) {
        self.bridge.prioritize_atlas_updates();
    }

    pub(super) fn contour_stats(&self) -> ContourStats {
        ContourStats {
            context_lost: self.bridge.context_lost_count(),
            context_restored: self.bridge.context_restored_count(),
            ..self.stats
        }
    }

    pub(super) fn atlas_pages(&self) -> u32 {
        (self.source_atlas.len() / crate::GAME_ATLAS_PAGE_BYTES) as u32 + self.streamed
    }

    pub(super) fn restored_count(&self) -> u32 {
        self.bridge.context_restored_count()
    }

    pub(super) fn grow(&mut self, pages: u32) -> Result<(), String> {
        let extra = pages - self.atlas_pages();
        self.bridge.grow(pages).map_err(error)?;
        self.streamed += extra;
        Ok(())
    }

    pub(super) fn update(
        &mut self,
        page: u32,
        origin: [u32; 2],
        size: [u32; 2],
        pixels: &[u8],
    ) -> Result<(), String> {
        use super::atlas_upload::patch;
        let base = self.source_atlas.len() / crate::GAME_ATLAS_PAGE_BYTES;
        if (page as usize) < base {
            patch::copy(&mut self.source_atlas, page, origin, size, pixels)?;
        } else {
            patch::validate(page, origin, size, pixels, self.atlas_pages())?;
        }
        self.bridge
            .patch(page, origin[0], origin[1], size[0], size[1], pixels)
            .map_err(error)
    }

    pub(super) fn buffer_bytes(&self) -> usize {
        self.bridge.buffer_bytes()
    }

    pub(super) fn texture_bytes(&self) -> usize {
        self.bridge.texture_bytes()
    }

    pub(super) fn source_bytes(&self) -> usize {
        self.source_atlas.capacity()
    }

    pub(super) fn staging_bytes(&self) -> usize {
        self.upload.resident_bytes()
            + (self.staging.capacity() + self.contours.capacity()) * INSTANCE_BYTES
            + self.layer_sort.resident_bytes()
    }

    pub(super) fn render_staged(
        &mut self,
        mut instances: Vec<Sprite>,
        fog_active: bool,
    ) -> Result<bool, String> {
        let result = self.render_with_clear(&mut instances, fog_active);
        self.staging = instances;
        result
    }

    pub(super) fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        Ok(Self {
            bridge: GlBridge::create(
                canvas,
                &coverage_shaders(&terrain_shaders(&terrain_vertex())),
                &instance_draws(),
                &atlas_store(crate::GAME_ATLAS_SIDE),
            )
            .map_err(error)?,
            source_atlas: Vec::new(),
            streamed: 0,
            stats: ContourStats::default(),
            upload: InstanceUpload::default(),
            staging: Vec::new(),
            layer_sort: Default::default(),
            contours: Vec::new(),
        })
    }

    #[cfg(test)]
    pub(super) fn upload(&mut self, pixels: &[u8]) -> Result<(), String> {
        self.upload_owned(pixels.to_vec())
    }

    pub(super) fn upload_owned(&mut self, pixels: Vec<u8>) -> Result<(), String> {
        let pages = crate::atlas_pages(pixels.len()).ok_or("Invalid WebGL2 game atlas size")?;
        self.upload_streaming(pixels, pages)
    }

    pub(super) fn upload_streaming(&mut self, pixels: Vec<u8>, pages: u32) -> Result<(), String> {
        let base = crate::atlas_pages(pixels.len()).ok_or("Invalid WebGL2 game atlas size")?;
        let count = pages
            .checked_sub(base)
            .ok_or("Invalid WebGL2 atlas reserve")?;
        // The synchronous import borrows a WASM view. Keep its allocation alive
        // for restoration; JS refreshes the view if linear memory grows.
        self.bridge
            .upload(&pixels, &wasm_bindgen::memory(), count, pages)
            .map_err(error)?;
        self.source_atlas = pixels;
        self.streamed = count;
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn test_bridge(&self) -> &JsValue {
        self.bridge.as_ref()
    }

    pub(super) fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.bridge.resize(width, height).map_err(error)
    }

    /// Normalizes caller-owned depths in place without changing layer order.
    /// Pass fresh world depths, not instances normalized by an earlier call.
    /// False means no frame was submitted (zero backing size or lost context).
    pub(super) fn render(&mut self, sprites: &mut [Sprite]) -> Result<bool, String> {
        self.render_with_clear(sprites, false)
    }

    pub(super) fn render_with_clear(
        &mut self,
        sprites: &mut [Sprite],
        black: bool,
    ) -> Result<bool, String> {
        sprites
            .len()
            .checked_mul(INSTANCE_BYTES)
            .filter(|bytes| *bytes <= MAX_INSTANCE_BYTES)
            .ok_or_else(|| "WebGL2 instance buffer exceeds 64 MiB".to_owned())?;
        let world_count = Sprite::painter_start(sprites);
        let ground_start = sprites[..world_count]
            .iter()
            .position(Sprite::is_ground)
            .unwrap_or(world_count);
        let ground_end =
            ground_start + sprites[ground_start..world_count].partition_point(Sprite::is_ground);
        // Gathered shadows form one run, after the decks among the ground art.
        let ground = &sprites[ground_start..ground_end];
        let first = ground.iter().position(Sprite::gathered_shadow);
        let shadow_start = ground_start + first.unwrap_or(0);
        let shadow_end = shadow_start
            + sprites[shadow_start..ground_end].partition_point(Sprite::gathered_shadow);
        let depth = normalize_depths_with_stats(sprites);
        // wasm-bindgen borrows a memory view for this synchronous import.
        // JS uploads the changed range synchronously and never retains its view.
        // The bounded Rust snapshot advances only when a frame is accepted.
        let bytes = bytemuck::cast_slice(sprites);
        self.contours.clear();
        if depth.effects() {
            self.contours.extend(
                sprites
                    .iter()
                    .filter(|sprite| sprite.effect_candidate())
                    .copied(),
            );
        }
        let hover = self.contours.iter().any(|sprite| sprite.pages[3] & 48 != 0);
        let changed = self.upload.changed(bytes);
        let presented = self
            .bridge
            .render(
                bytes,
                bytemuck::cast_slice(&self.contours),
                world_count,
                ground_start,
                shadow_start,
                shadow_end,
                ground_end,
                black,
                depth.effects(),
                hover,
                changed.start,
                changed.end,
            )
            .map_err(error)?;
        if presented {
            self.upload.commit(bytes, changed);
            self.stats.record(depth);
        }
        Ok(presented)
    }
}

impl Drop for WebGlRenderer {
    fn drop(&mut self) {
        self.bridge.dispose();
    }
}

fn error(value: JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "WebGL2 graphics operation failed".to_owned())
}
