//! Screen layers that must not add up where sprites overlap: cast shadows
//! keep the strongest value per pixel and hidden units form one silhouette.
use super::{draw, instance_buffer::InstanceBuffer, occlusion};
use std::ops::Range;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Beyond this many backing pixels the soft shadow layer is half as wide.
const FULL_SIZE_PIXELS: u32 = 1_048_576;

#[derive(Default)]
pub(super) struct Overlays {
    /// Runs of units that may stand behind something tall.
    pub(super) hidden: Vec<Range<u32>>,
    shadows: Option<Shadows>,
    silhouettes: Option<Silhouettes>,
}

struct Layer {
    size: [u32; 2],
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Layer {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen layer"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        Self {
            size,
            texture,
            view,
        }
    }
}

struct Shadows {
    gather: wgpu::RenderPipeline,
    lay: wgpu::RenderPipeline,
    layer: Layer,
    group: wgpu::BindGroup,
}

struct Silhouettes {
    gather: wgpu::RenderPipeline,
    outline: wgpu::RenderPipeline,
    layer: Layer,
    group: wgpu::BindGroup,
}

impl Overlays {
    pub(super) fn resident_bytes(&self) -> usize {
        self.hidden.capacity() * std::mem::size_of::<Range<u32>>()
    }

    pub(super) fn texture_bytes(&self) -> usize {
        let layers = [
            self.shadows.as_ref().map(|s| s.layer.size),
            self.silhouettes.as_ref().map(|s| s.layer.size),
        ];
        layers
            .into_iter()
            .flatten()
            .map(|[width, height]| width as usize * height as usize * 4)
            .sum()
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        instances: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        mask: &wgpu::TextureView,
        [width, height]: [u32; 2],
        shadows: bool,
    ) {
        if shadows && self.shadows.is_none() {
            let half = if width * height > FULL_SIZE_PIXELS {
                2
            } else {
                1
            };
            let shader = shader(device);
            let gather = pipeline(
                device,
                &shader,
                ("vs_main", "fs_gather_shadow"),
                Some(instances),
                &[Some(target(FORMAT, Some(strongest())))],
                false,
            );
            let lay = pipeline(
                device,
                &shader,
                ("vs_screen", "fs_shadow_layer"),
                None,
                &[
                    Some(target(format, Some(wgpu::BlendState::ALPHA_BLENDING))),
                    Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::R8Uint,
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    }),
                ],
                true,
            );
            let layer = Layer::new(device, [width.div_ceil(half), height.div_ceil(half)]);
            let group = group(device, &lay, &[(3, &layer.view)]);
            self.shadows = Some(Shadows {
                gather,
                lay,
                layer,
                group,
            });
        }
        if !self.hidden.is_empty() && self.silhouettes.is_none() {
            let shader = shader(device);
            let gather = pipeline(
                device,
                &shader,
                ("vs_unit_contour", "fs_silhouette"),
                Some(instances),
                &[Some(target(FORMAT, None))],
                false,
            );
            let outline = pipeline(
                device,
                &shader,
                ("vs_screen", "fs_outline"),
                None,
                &[Some(target(format, Some(wgpu::BlendState::ALPHA_BLENDING)))],
                false,
            );
            let layer = Layer::new(device, [width, height]);
            let group = group(device, &outline, &[(4, mask), (3, &layer.view)]);
            self.silhouettes = Some(Silhouettes {
                gather,
                outline,
                layer,
                group,
            });
        }
    }

    /// The canvas changed size: the next frame makes layers that fit it.
    pub(super) fn release(&mut self) {
        if let Some(shadows) = self.shadows.take() {
            shadows.layer.texture.destroy();
        }
        if let Some(silhouettes) = self.silhouettes.take() {
            silhouettes.layer.texture.destroy();
        }
    }

    pub(super) fn gather_shadows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        instances: &InstanceBuffer,
        ranges: &[Range<u32>],
    ) {
        let Some(shadows) = self.shadows.as_ref().filter(|_| !ranges.is_empty()) else {
            return;
        };
        let mut pass = begin(
            encoder,
            "cast shadows",
            &shadows.layer.view,
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        pass.set_pipeline(&shadows.gather);
        instances.set_on(&mut pass);
        for range in ranges {
            pass.draw(0..6, range.clone());
        }
    }

    /// Inside the world pass, where the first shadow would have drawn.
    pub(super) fn lay_shadows(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(shadows) = &self.shadows {
            pass.set_pipeline(&shadows.lay);
            pass.set_bind_group(0, &shadows.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    pub(super) fn outline_hidden(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        instances: &InstanceBuffer,
    ) {
        let Some(found) = self
            .silhouettes
            .as_ref()
            .filter(|_| !self.hidden.is_empty())
        else {
            return;
        };
        {
            let mut pass = begin(
                encoder,
                occlusion::PASS,
                &found.layer.view,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            );
            pass.set_pipeline(&found.gather);
            instances.set_on(&mut pass);
            for range in &self.hidden {
                pass.draw(0..6, range.clone());
            }
        }
        let mut pass = begin(encoder, "hidden unit outline", view, wgpu::LoadOp::Load);
        pass.set_pipeline(&found.outline);
        pass.set_bind_group(0, &found.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shared world shader"),
        source: wgpu::ShaderSource::Wgsl(draw::shader_source(false).into()),
    })
}

fn target(format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

fn strongest() -> wgpu::BlendState {
    let max = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    wgpu::BlendState {
        color: max,
        alpha: max,
    }
}

/// Instance draws use the sprite bindings. Screen triangles derive their own
/// layout from the layer they read.
fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    (vertex, fragment): (&str, &str),
    instances: Option<&wgpu::BindGroupLayout>,
    targets: &[Option<wgpu::ColorTargetState>],
    in_world_pass: bool,
) -> wgpu::RenderPipeline {
    let layout = instances.map(|sprites| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("screen layer gather layout"),
            bind_group_layouts: &[Some(sprites)],
            immediate_size: 0,
        })
    });
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4,
        3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32x4
    ];
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<super::Sprite>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &attributes,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("screen layer pipeline"),
        layout: layout.as_ref(),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            buffers: if instances.is_some() { &buffers } else { &[] },
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            targets,
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: in_world_pass.then(|| wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    views: &[(u32, &wgpu::TextureView)],
) -> wgpu::BindGroup {
    let entries: Vec<_> = views
        .iter()
        .map(|&(binding, view)| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("screen layer"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}
