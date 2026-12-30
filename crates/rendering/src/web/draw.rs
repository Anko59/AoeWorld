//! Source specialization keeps the ground mixer off ordinary GPU primitives.
//! Contiguous runs preserve painter order, depth ties and transparent coverage.
use super::Sprite;
use std::{borrow::Cow, ops::Range};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Plain,
    Mixed,
    Ground,
    /// Cast shadows: gathered into their own layer and laid once.
    Shadow,
}

impl Sprite {
    /// A shadow that goes into the shared layer instead of being blended alone.
    pub(crate) fn gathered_shadow(&self) -> bool {
        self.is_ground() && self.pages[3] & (Self::CAST_SHADOW | Self::DECK) == Self::CAST_SHADOW
    }

    /// Ground whose neighbouring materials meet inside the face.
    pub(crate) fn mixes_ground(&self) -> bool {
        self.color[3] == -3.0
            && self.color[2] as u32 % 8 == 6
            && self.pages[3] & 1 != 0
            && self.terrain_blend[0][2] as u32 & 3 != 0
    }
}

#[cfg(test)]
pub(super) fn draw_ranges(instances: &[Sprite]) -> Vec<(Range<u32>, Kind)> {
    let mut ranges = Vec::new();
    write_draw_ranges(instances, &mut ranges);
    ranges
}

pub(super) fn write_draw_ranges(instances: &[Sprite], ranges: &mut Vec<(Range<u32>, Kind)>) {
    ranges.clear();
    for (index, sprite) in instances.iter().enumerate() {
        let kind = if sprite.gathered_shadow() {
            Kind::Shadow
        } else if sprite.is_ground() {
            Kind::Ground
        } else if sprite.mixes_ground() {
            Kind::Mixed
        } else {
            Kind::Plain
        };
        if let Some((range, prior)) = ranges.last_mut() {
            if *prior == kind {
                range.end = index as u32 + 1;
                continue;
            }
        }
        ranges.push((index as u32..index as u32 + 1, kind));
    }
}

/// Filter eligible runs without repacking, re-uploading or changing painter order.
/// Hidden units and hovered bodies go to different programs.
pub(super) fn write_contour_ranges(
    instances: &[Sprite],
    hover: bool,
    ranges: &mut Vec<Range<u32>>,
) {
    ranges.clear();
    for (index, sprite) in instances.iter().enumerate() {
        if !sprite.effect_candidate() || (sprite.pages[3] & 48 != 0) != hover {
            continue;
        }
        let index = index as u32;
        if let Some(range) = ranges.last_mut()
            && range.end == index
        {
            range.end += 1;
        } else {
            ranges.push(index..index + 1);
        }
    }
}

pub(super) fn shader_source(mixed: bool) -> &'static str {
    super::shaders::source(mixed)
}

pub(super) fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    mixed: bool,
) -> wgpu::RenderPipeline {
    pipeline_for(device, layout, format, mixed, None, Some(true))
}

pub(super) fn painter_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    pipeline_for(device, layout, format, false, None, Some(false))
}

pub(super) fn ground_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    pipeline_for(device, layout, format, false, None, None)
}

pub(super) fn contour_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    mask: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    pipeline_for(device, layout, format, false, Some(mask), None)
}

fn pipeline_for(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    mixed: bool,
    mask: Option<&wgpu::BindGroupLayout>,
    tested_depth_write: Option<bool>,
) -> wgpu::RenderPipeline {
    let mut layouts = vec![Some(layout)];
    layouts.extend(mask.map(Some));
    let mut targets = vec![Some(wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    if mask.is_none() {
        targets.push(Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::R8Uint,
            blend: None,
            write_mask: wgpu::ColorWrites::RED,
        }));
    }
    let entries = if mask.is_some() {
        ("vs_unit_contour", "fs_unit_contour")
    } else {
        ("vs_main", "fs_main")
    };
    let depth = (
        tested_depth_write.unwrap_or(false),
        if tested_depth_write.is_some() {
            wgpu::CompareFunction::LessEqual
        } else {
            wgpu::CompareFunction::Always
        },
    );
    build(
        device,
        mixed,
        entries,
        Some(&layouts),
        &targets,
        Some(depth),
    )
}

/// Sprite pipelines name their layouts and read the instance buffer. Screen
/// triangles pass none and derive theirs from the layer they read.
pub(super) fn build(
    device: &wgpu::Device,
    mixed: bool,
    (vertex, fragment): (&str, &str),
    layouts: Option<&[Option<&wgpu::BindGroupLayout>]>,
    targets: &[Option<wgpu::ColorTargetState>],
    depth: Option<(bool, wgpu::CompareFunction)>,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shared world shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(shader_source(mixed))),
    });
    let layout = layouts.map(|bind_group_layouts| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite pipeline layout"),
            bind_group_layouts,
            immediate_size: 0,
        })
    });
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4,
        3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32x4
    ];
    let instances = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Sprite>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &attributes,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sprite pipeline"),
        layout: layout.as_ref(),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(vertex),
            buffers: if layouts.is_some() { &instances } else { &[] },
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(fragment),
            targets,
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: depth.map(|(write, compare)| wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
