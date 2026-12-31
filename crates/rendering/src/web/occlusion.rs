//! GPU-only coverage: one byte per backing pixel, and the world passes.
use super::Renderer;

pub(super) const PASS: &str = "hidden units and resource hover contours";

pub(super) struct Mask {
    pub(super) texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}
impl Mask {
    pub(super) fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        Self::of(device, width, height, wgpu::TextureFormat::R8Uint)
    }

    /// One screen-sized texture that a pass writes and a later one reads.
    pub(super) fn of(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen coverage or layer"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view }
    }
}

impl Renderer {
    /// Shared by presentation and GPU readback tests, including both passes.
    pub(crate) fn encode_world(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        count: u32,
        clear: wgpu::Color,
    ) {
        let depth = &self.depth_view;
        self.overlays
            .gather_shadows(encoder, &self.instances, &self.draws);
        {
            let clear = wgpu::LoadOp::Clear(clear);
            let empty = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            let colours = [
                Some(attachment(view, clear)),
                Some(attachment(&self.mask.view, empty)),
            ];
            let far = Some((depth, wgpu::LoadOp::Clear(1.0)));
            let mut pass = begin(
                encoder,
                "world colour and occlusion coverage",
                &colours,
                far,
            );
            self.draw_on(&mut pass, count);
        }
        if self.has_occlusion {
            self.overlays.outline_hidden(encoder, view, &self.instances);
        }
    }
}

#[inline(never)]
pub(super) fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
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
        label: Some("occlusion mask"),
        layout,
        entries: &entries,
    })
}

#[inline(never)]
pub(super) fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    color_attachments: &[Option<wgpu::RenderPassColorAttachment<'_>>],
    depth: Option<(&wgpu::TextureView, wgpu::LoadOp<f32>)>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments,
        depth_stencil_attachment: depth.map(|(view, load)| {
            wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }
        }),
        ..Default::default()
    })
}

pub(super) fn attachment(
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load,
            store: wgpu::StoreOp::Store,
        },
    }
}
