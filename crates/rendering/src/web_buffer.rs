use super::{InstanceUpload, Sprite};
use crate::surface_mesh::ProjectedSurfaceTriangle;
use wgpu::{BindGroup, BindGroupLayout, Buffer, Device, Queue, Sampler, TextureView};

pub(crate) const INITIAL_CAPACITY: usize = super::CAPACITY
    + crate::surface_mesh::MAX_SURFACE_TRIANGLES
    + crate::game_grid::SELECTION_RING_SPRITES;
/// Hard per-WebGPU instance-buffer resource bound. Supported frame lists grow
/// to their exact requirement up to this bound; larger lists fail before data
/// allocation or queue submission instead of overflowing the buffer.
pub(crate) const MAX_BUFFER_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_CAPACITY: usize =
    (MAX_BUFFER_BYTES / std::mem::size_of::<Sprite>() as u64) as usize;

pub(crate) struct InstanceBuffer {
    buffer: Buffer,
    bind_group: BindGroup,
    capacity: usize,
    upload: InstanceUpload,
}

impl InstanceBuffer {
    pub(crate) fn new(
        device: &Device,
        layout: &BindGroupLayout,
        atlas_view: &TextureView,
        sampler: &Sampler,
    ) -> Self {
        let buffer = create_buffer(device, INITIAL_CAPACITY);
        let bind_group = create_bind_group(device, layout, atlas_view, sampler);
        Self {
            buffer,
            bind_group,
            capacity: INITIAL_CAPACITY,
            upload: InstanceUpload::default(),
        }
    }

    pub(crate) fn ensure_capacity(
        &mut self,
        required: usize,
        device: &Device,
    ) -> Result<(), String> {
        validate_capacity(required)?;
        if required <= self.capacity {
            return Ok(());
        }
        let buffer = create_buffer(device, required);
        self.buffer.destroy();
        self.buffer = buffer;
        self.capacity = required;
        self.upload.invalidate();
        Ok(())
    }

    pub(crate) fn write(&mut self, queue: &Queue, instances: &[Sprite]) {
        debug_assert!(instances.len() <= self.capacity);
        let bytes = bytemuck::cast_slice(instances);
        let changed = self.upload.changed(bytes);
        if !changed.is_empty() {
            queue.write_buffer(&self.buffer, changed.start as u64, &bytes[changed.clone()]);
        }
        self.upload.commit(bytes, changed);
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        self.upload.resident_bytes()
    }

    pub(crate) fn rebind_resources(
        &mut self,
        device: &Device,
        layout: &BindGroupLayout,
        atlas_view: &TextureView,
        sampler: &Sampler,
    ) {
        self.bind_group = create_bind_group(device, layout, atlas_view, sampler);
    }

    pub(crate) fn set_on(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
    }

    #[cfg(test)]
    pub(crate) const fn capacity(&self) -> usize {
        self.capacity
    }

    pub(crate) fn bytes(&self) -> usize {
        usize::try_from(self.buffer.size()).unwrap_or(usize::MAX)
    }
}

pub(crate) fn required_capacity(
    surfaces: &[ProjectedSurfaceTriangle],
    sprites: &[Sprite],
) -> Result<usize, String> {
    required_instance_count(surfaces.len(), sprites.len())
}

pub(crate) fn required_instance_count(surfaces: usize, sprites: usize) -> Result<usize, String> {
    let count = surfaces
        .checked_add(sprites)
        .ok_or_else(|| "WebGPU instance count overflowed".to_owned())?;
    validate_capacity(count)?;
    Ok(count)
}

fn validate_capacity(capacity: usize) -> Result<(), String> {
    if capacity > MAX_CAPACITY {
        return Err(format!(
            "visible world layers exceed the {MAX_BUFFER_BYTES}-byte WebGPU instance bound"
        ));
    }
    Ok(())
}

fn create_buffer(device: &Device, capacity: usize) -> Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sprite instances"),
        size: (capacity * std::mem::size_of::<Sprite>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_bind_group(
    device: &Device,
    layout: &BindGroupLayout,
    atlas_view: &TextureView,
    sampler: &Sampler,
) -> BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sprite data"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn screen_to_clip(x: f64, y: f64, width: f64, height: f64) -> [f32; 2] {
    [
        (x / width * 2.0 - 1.0) as f32,
        (1.0 - y / height * 2.0) as f32,
    ]
}

pub(crate) fn surface_instance(
    triangle: &ProjectedSurfaceTriangle,
    viewport: [f64; 2],
    depth_origin: f64,
) -> Sprite {
    let mut points = [[0.0; 2]; 3];
    let mut depths = [0.0; 3];
    for index in 0..3 {
        let point = triangle.points[index];
        points[index] = screen_to_clip(
            point.screen.x,
            point.screen.y,
            viewport[0].max(1.0),
            viewport[1].max(1.0),
        );
        depths[index] = (crate::surface_mesh::surface_render_depth(point.world, triangle.skirt())
            - depth_origin) as f32;
    }
    let cliff_blend = matches!(triangle.material, 4 | 7)
        && triangle.floor_strengths.is_some()
        && triangle.texture_materials.is_none();
    let landscape = (triangle.vegetated() || cliff_blend)
        && triangle.tint <= 3
        && !triangle.skirt()
        && triangle.appearance & 1 != 0;
    let floors = if landscape && triangle.texture_blend.is_some() {
        triangle.floor_strengths
    } else {
        None
    };
    let second = points[1];
    let third = points[2];
    let blend = triangle.texture_blend;
    // A face over several world tiles carries its corners in tile units, its
    // origin tile and its layer materials; the fragment resolves each frame.
    let tiled = (triangle.mode() == crate::surface_mesh::directory::TILED).then(|| {
        let local = crate::surface_mesh::directory::locals(triangle).map(|l| l.map(|v| v as f32));
        let mut uv = [local[0][0], local[0][1], local[1][0], local[1][1]];
        let mut last = local[2];
        if let Some(stencil) = crate::surface_mesh::mix::coast::overlay(triangle) {
            // Refined corners are unit tile coordinates. Leave a half-tile
            // margin for sculpted banks. Three bytes fit exactly in an f32.
            let axis = |i: usize| {
                local.iter().enumerate().fold(0_u32, |word, (k, p)| {
                    word | (((p[i] * 128.0 + 64.0).round().clamp(0.0, 255.0) as u32) << (8 * k))
                }) as f32
            };
            uv = stencil;
            last = [-1.0 - axis(0), axis(1)];
        }
        let mix = triangle.mix;
        let share =
            |corner: usize| f32::from(u16::from(mix[corner]) | u16::from(mix[3 + corner]) << 8);
        let full = crate::surface_mesh::mix::support::packed(triangle);
        let controls = if triangle.appearance == crate::surface_mesh::mix::coast::COAST {
            blend.map(|addresses| addresses[1])
        } else {
            None
        };
        let sheets = full.map(crate::surface_mesh::mix::support::palette);
        let palette = sheets.map(crate::surface_mesh::mix::support::palette_words);
        let mode = if full.is_some() {
            3.0
        } else {
            match mix {
                [0, 0, 0, 0, 0, 0] => 0.0,
                [_, _, _, 0, 0, 0] => 1.0,
                _ => 2.0,
            }
        };
        let layers = triangle
            .texture_materials
            .unwrap_or([triangle.material; 3])
            .map(u32::from);
        let third = sheets.map_or(controls.map_or(layers[2], |c| c.page), |p| {
            p.into_iter()
                .filter(|material| *material != crate::surface_mesh::mix::support::EMPTY)
                .count() as u32
        });
        (
            uv,
            // Modes 1/2 carry overlay and middle shares. Mode 3 carries four
            // observations per corner and the palette in the spare words, the
            // third one above the mode bits.
            [
                [
                    last[0],
                    last[1],
                    crate::surface_mesh::mix::support::mode_word(
                        mode as u32,
                        palette.map_or(0.0, |p| p[2]),
                    ),
                    palette.map_or(0.0, |p| p[0]),
                ],
                controls.map(|c| c.uv).unwrap_or([
                    full.map_or(share(0), |p| p[0] as f32),
                    full.map_or(share(1), |p| p[1] as f32),
                    full.map_or(share(2), |p| p[2] as f32),
                    palette.map_or(0.0, |p| p[1]),
                ]),
            ],
            [
                // Tiled packets carry a signed x. A 01 prefix tags a road,
                // leaving eleven link/style bits and nineteen coordinate bits.
                if triangle.road() == 0 {
                    triangle.texture_tile[0] as u32
                } else {
                    1 << 30
                        | u32::from(triangle.road()) << 19
                        | (triangle.texture_tile[0] as u32 & 0x7ffff)
                },
                triangle.texture_tile[1] as u32,
                layers[0] | layers[1] << 8 | third << 16,
            ],
        )
    });
    let relief = triangle.relief();
    match triangle.texture_uv {
        Some(uv) => Sprite {
            position: points[0],
            radius: second,
            color: [
                third[0],
                third[1],
                f32::from(triangle.tint) * 8.0
                    + f32::from(triangle.mode())
                    + f32::from(triangle.wear()) * 256.0
                    + crate::surface_mesh::relief::packed(relief) as f32
                        * crate::surface_mesh::relief::PACKET_SCALE,
                if blend.is_some() { -3.0 } else { -1.0 },
            ],
            uv: tiled.map_or(uv.uv, |packet| packet.0),
            depths: [
                depths[0],
                depths[1],
                depths[2],
                floors.map_or(0.0, crate::surface_mesh::landscape::pack_floors),
            ],
            terrain_blend: tiled.map_or(
                blend
                    .map(|addresses| {
                        let mut layers = addresses.map(|address| address.uv);
                        // Native slopes use two cropped textures. The spare third
                        // rectangle holds the tile and a negative road mask.
                        if tiled.is_none() && triangle.road() != 0 {
                            let [x, y] = triangle.texture_tile;
                            layers[1] = [x as f32, y as f32, 0.0, -f32::from(triangle.road())];
                        }
                        layers
                    })
                    .unwrap_or([[0.0; 4]; 2]),
                |packet| packet.1,
            ),
            pages: [
                tiled.map_or(uv.page, |packet| packet.2[0]),
                tiled.map_or(blend.map_or(0, |a| a[0].page), |packet| packet.2[1]),
                tiled.map_or(blend.map_or(0, |a| a[1].page), |packet| packet.2[2]),
                if landscape {
                    (triangle.appearance & !crate::surface_mesh::landscape::INTERPOLATED_FLOOR)
                        | if floors.is_some() {
                            crate::surface_mesh::landscape::INTERPOLATED_FLOOR
                        } else {
                            0
                        }
                } else {
                    0
                },
            ],
        },
        None => Sprite {
            position: points[0],
            radius: second,
            // The vertex shade codes ride color.z as for textured ground.
            color: [
                third[0],
                third[1],
                crate::surface_mesh::relief::packed(relief) as f32
                    * crate::surface_mesh::relief::PACKET_SCALE,
                -2.0,
            ],
            uv: [triangle.color[0], triangle.color[1], triangle.color[2], 1.0],
            depths: [depths[0], depths[1], depths[2], 0.0],
            terrain_blend: [[0.0; 4]; 2],
            pages: [0; 4],
        },
    }
}
