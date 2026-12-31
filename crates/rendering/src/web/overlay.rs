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
    shadows: Option<Screen>,
    silhouettes: Option<Screen>,
}

/// Sprites gathered into a layer, then painted onto the screen at once.
struct Screen {
    gather: wgpu::RenderPipeline,
    paint: wgpu::RenderPipeline,
    layer: occlusion::Mask,
    group: wgpu::BindGroup,
    /// The coverage mask, for a gathering that asks what hides each sprite.
    asks: Option<wgpu::BindGroup>,
}

impl Screen {
    fn new(
        device: &wgpu::Device,
        [width, height]: [u32; 2],
        gather: wgpu::RenderPipeline,
        paint: wgpu::RenderPipeline,
        mask: Option<&wgpu::TextureView>,
    ) -> Self {
        let layer = occlusion::Mask::of(device, width, height, FORMAT);
        let mut views = vec![(3, &layer.view)];
        views.extend(mask.map(|mask| (4, mask)));
        let group = occlusion::group(device, &paint.get_bind_group_layout(0), &views);
        Self {
            gather,
            paint,
            layer,
            group,
            asks: None,
        }
    }

    fn gather(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        instances: &InstanceBuffer,
        ranges: &mut dyn Iterator<Item = &Range<u32>>,
    ) {
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let colours = [Some(occlusion::attachment(&self.layer.view, clear))];
        let mut pass = occlusion::begin(encoder, label, &colours, None);
        pass.set_pipeline(&self.gather);
        instances.set_on(&mut pass);
        if let Some(asks) = &self.asks {
            pass.set_bind_group(1, asks, &[]);
        }
        for range in ranges {
            pass.draw(0..6, range.clone());
        }
    }

    fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.paint);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Overlays {
    pub(super) fn resident_bytes(&self) -> usize {
        self.hidden.capacity() * std::mem::size_of::<Range<u32>>()
    }

    pub(super) fn texture_bytes(&self) -> usize {
        [&self.shadows, &self.silhouettes]
            .into_iter()
            .flatten()
            .map(|s| s.layer.texture.width() as usize * s.layer.texture.height() as usize * 4)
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
        let sprites = [Some(instances)];
        let blended = |format| target(format, Some(wgpu::BlendState::ALPHA_BLENDING));
        let build = |entries, layouts, targets: &[_], depth| {
            draw::build(device, false, entries, layouts, targets, depth)
        };
        if shadows && self.shadows.is_none() {
            let gather = build(
                ("vs_main", "fs_gather_shadow"),
                Some(&sprites[..]),
                &[target(FORMAT, Some(strongest()))],
                None,
            );
            // Painted inside the world pass, leaving its coverage untouched.
            let paint = build(
                ("vs_screen", "fs_shadow_layer"),
                None,
                &[
                    blended(format),
                    Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::R8Uint,
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    }),
                ],
                Some((false, wgpu::CompareFunction::Always)),
            );
            let half = if width * height > FULL_SIZE_PIXELS {
                2
            } else {
                1
            };
            let size = [width.div_ceil(half), height.div_ceil(half)];
            self.shadows = Some(Screen::new(device, size, gather, paint, None));
        }
        if !self.hidden.is_empty() && self.silhouettes.is_none() {
            let asked = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("coverage asked by hidden units"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });
            let hiding = [Some(instances), Some(&asked)];
            let gather = build(
                ("vs_hidden_unit", "fs_silhouette"),
                Some(&hiding[..]),
                &[target(FORMAT, None)],
                None,
            );
            let paint = build(("vs_screen", "fs_outline"), None, &[blended(format)], None);
            let size = [width, height];
            let mut screen = Screen::new(device, size, gather, paint, Some(mask));
            screen.asks = Some(occlusion::group(device, &asked, &[(0, mask)]));
            self.silhouettes = Some(screen);
        }
    }

    /// The canvas changed size: the next frame makes layers that fit it.
    pub(super) fn release(&mut self) {
        for slot in [&mut self.shadows, &mut self.silhouettes] {
            if let Some(screen) = slot.take() {
                screen.layer.texture.destroy();
            }
        }
    }

    pub(super) fn gather_shadows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        instances: &InstanceBuffer,
        draws: &[(Range<u32>, draw::Kind)],
    ) {
        let mut ranges = draws
            .iter()
            .filter(|(_, kind)| *kind == draw::Kind::Shadow)
            .map(|(range, _)| range)
            .peekable();
        if let Some(shadows) = &self.shadows
            && ranges.peek().is_some()
        {
            shadows.gather(encoder, "cast shadows", instances, &mut ranges);
        }
    }

    /// Inside the world pass, where the first shadow would have drawn.
    pub(super) fn lay_shadows(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(shadows) = &self.shadows {
            shadows.paint(pass);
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
        found.gather(encoder, occlusion::PASS, instances, &mut self.hidden.iter());
        let colours = [Some(occlusion::attachment(view, wgpu::LoadOp::Load))];
        found.paint(&mut occlusion::begin(
            encoder,
            "hidden unit outline",
            &colours,
            None,
        ));
    }
}

fn target(
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    })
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
