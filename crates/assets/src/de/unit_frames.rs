//! The same compositor handles every drawable DAT graphic and delta layer.
use super::unit_catalog::particles::Sheet;
use super::{GRAPHICS, compose, read_bounded, unit_catalog::Selected};
use crate::{Error, invalid, pack::atlas::Planes, sld};
use std::path::Path;
pub(super) fn hash(install: &Path, source: &Selected) -> Result<String, Error> {
    let mut hash = blake3::Hasher::new();
    hash.update(format!("{source:?}").as_bytes());
    for part in &source.parts {
        let bytes = read_bounded(
            &install
                .join(GRAPHICS)
                .join(format!("{}.sld", part.animation.file)),
        )?;
        hash.update(&bytes);
    }
    if let Some(particle) = &source.particle {
        for path in particle.paths(install) {
            hash.update(&read_bounded(&path)?);
        }
    }
    Ok(hash.finalize().to_hex().to_string())
}
pub(super) struct Decoder {
    source: Option<Selected>,
    parts: Vec<Cells>,
    textures: Vec<crate::dds::Texture>,
    particle: Option<Sheet>,
    bridge: Option<super::bridge_bake::Baker>,
}

enum Cells {
    Sequential(sld::Stream),
    Repeated(Vec<sld::Frame>),
}

impl Cells {
    fn len(&self) -> usize {
        match self {
            Self::Sequential(stream) => stream.len(),
            Self::Repeated(frames) => frames.len(),
        }
    }

    fn frame(&mut self, index: usize) -> Result<&sld::Frame, Error> {
        match self {
            Self::Sequential(stream) => stream.frame(index),
            Self::Repeated(frames) => frames
                .get(index)
                .ok_or_else(|| invalid("DE unit", index, "missing delta cell")),
        }
    }
}

impl Decoder {
    pub fn streamed(bytes: Vec<u8>) -> Result<Self, Error> {
        Ok(Self {
            source: None,
            parts: vec![Cells::Sequential(sld::Stream::new(bytes)?)],
            textures: Vec::new(),
            particle: None,
            bridge: None,
        })
    }
    pub fn bridge(baker: super::bridge_bake::Baker) -> Self {
        Self {
            source: None,
            parts: Vec::new(),
            textures: Vec::new(),
            particle: None,
            bridge: Some(baker),
        }
    }
    pub fn particle(install: &Path, particle: &Sheet) -> Result<Self, Error> {
        Ok(Self {
            source: None,
            parts: Vec::new(),
            textures: particle.load(install)?,
            particle: Some(particle.clone()),
            bridge: None,
        })
    }
    pub fn new(install: &Path, source: &Selected) -> Result<Self, Error> {
        if let Some(particle) = &source.particle {
            return Self::particle(install, particle);
        }
        let mut parts = Vec::new();
        let mut retained_bytes = 0usize;
        let last_phase = f64::from(source.frames.saturating_sub(1)) * f64::from(source.seconds);
        for part in &source.parts {
            let a = &part.animation;
            let path = install.join(GRAPHICS).join(format!("{}.sld", a.file));
            let bytes = read_bounded(&path)?;
            // Direction-independent layers repeat across rows. Shorter looping
            // layers also need random access. Stream the rest one cell at a time.
            let repeated = source.parts.len() > 1
                && a.frames > 1
                && (a.angles == 1
                    || (a.seconds > 0.0
                        && (a.frames != source.frames || a.seconds != source.seconds)
                        && last_phase
                            >= f64::from(a.frames) * f64::from(a.seconds)
                                + f64::from(a.replay_delay)));
            let cells = if repeated {
                let frames = sld::parse(&bytes).inspect_err(|_| {
                    eprintln!("SLD decode failed: {}", path.display());
                })?;
                retained_bytes += frames
                    .iter()
                    .flat_map(|f| [&f.main, &f.shadow, &f.player].into_iter().flatten())
                    .map(|l| l.pixels.len() * 4)
                    .sum::<usize>();
                Cells::Repeated(frames)
            } else {
                retained_bytes += bytes.len();
                Cells::Sequential(sld::Stream::new(bytes)?)
            };
            if retained_bytes > 256 * 1024 * 1024 {
                return Err(invalid("DE unit", 0, "delta source memory bound"));
            }
            parts.push(cells);
        }
        Ok(Self {
            source: Some(source.clone()),
            textures: Vec::new(),
            parts,
            particle: None,
            bridge: None,
        })
    }
    pub fn len(&self) -> usize {
        if self.bridge.is_some() {
            return super::bridge_bake::CELLS;
        }
        if let Some(particle) = &self.particle {
            return particle.len();
        }
        self.source
            .as_ref()
            .map_or_else(|| self.parts[0].len(), |s| usize::from(s.cells))
    }
    pub fn frame(&mut self, index: usize) -> Result<Planes, Error> {
        if let Some(bridge) = &self.bridge {
            return bridge.frame(index);
        }
        if let Some(particle) = &self.particle {
            return particle.frame(&self.textures, index);
        }
        if let [part] = self.parts.as_mut_slice() {
            return part.frame(index).map(compose::planes);
        }
        let source = self
            .source
            .as_ref()
            .ok_or_else(|| invalid("DE unit", 0, "missing composite descriptor"))?;
        let row = index / usize::from(source.frames);
        let phase = index % usize::from(source.frames);
        let mut planes = Vec::new();
        let last = index + 1 == usize::from(source.cells);
        for (part, frames) in source.parts.iter().zip(&mut self.parts) {
            let a = &part.animation;
            let layer_phase = if a.frames == source.frames && a.seconds == source.seconds {
                phase
            } else if a.frames == 1 || a.seconds == 0.0 {
                0
            } else {
                // Sails and the hull can have their own DAT clocks.
                let elapsed = phase as f64 * f64::from(source.seconds);
                let seconds = f64::from(a.seconds);
                let period = f64::from(a.frames) * seconds + f64::from(a.replay_delay);
                ((elapsed % period / seconds) as usize).min(usize::from(a.frames - 1))
            };
            let index = if a.angles == 1 { 0 } else { row } * usize::from(a.frames) + layer_phase;
            let mut p = compose::planes(frames.frame(index)?);
            if last {
                // Validate trailing native cells even when this compositor
                // does not sample them.
                frames.frame(frames.len() - 1)?;
            }
            p.hotspot_x -= part.x;
            p.hotspot_y -= part.y;
            planes.push(p);
        }
        merge(&planes)
    }
}

pub(super) fn merge(parts: &[Planes]) -> Result<Planes, Error> {
    let left = parts.iter().map(|p| -p.hotspot_x).min().unwrap_or(0);
    let top = parts.iter().map(|p| -p.hotspot_y).min().unwrap_or(0);
    let right = parts
        .iter()
        .map(|p| i32::from(p.width) - p.hotspot_x)
        .max()
        .unwrap_or(1);
    let bottom = parts
        .iter()
        .map(|p| i32::from(p.height) - p.hotspot_y)
        .max()
        .unwrap_or(1);
    if !(1..=2044).contains(&(right - left)) || !(1..=2044).contains(&(bottom - top)) {
        return Err(invalid("DE unit", 0, "composite extent bound"));
    }
    let mut out = Planes::blank((right - left) as u16, (bottom - top) as u16, -left, -top);
    let target_colors = out.color.as_chunks_mut::<4>().0;
    let target_players = out.player.as_chunks_mut::<4>().0;
    for p in parts {
        let colors = p.color.as_chunks::<4>().0;
        let players = p.player.as_chunks::<4>().0;
        for y in 0..usize::from(p.height) {
            for x in 0..usize::from(p.width) {
                let from = y * usize::from(p.width) + x;
                let dx = x as i32 - p.hotspot_x - left;
                let dy = y as i32 - p.hotspot_y - top;
                let to = dy as usize * usize::from(out.width) + dx as usize;
                blend_color(
                    &mut target_colors[to],
                    &mut target_players[to],
                    colors[from],
                    players[from],
                );
                out.shadow[to * 4 + 3] = out.shadow[to * 4 + 3].max(p.shadow[from * 4 + 3]);
            }
        }
    }
    Ok(out)
}

fn blend_color(base: &mut [u8; 4], owner: &mut [u8; 4], top: [u8; 4], tint: [u8; 4]) {
    if top[3] == 0 && tint[3] == 0 {
        return;
    }
    if top[3] == 255 || tint[3] == 255 || (base[3] == 0 && owner[3] == 0) {
        *base = top;
        *owner = tint;
        return;
    }

    // Retain the contributions of literal colour and team tint separately.
    // DDS smoke is translucent, so it only covers part of the SLD underneath.
    const FULL: u64 = 255 * 255;
    let top_owner = u64::from(tint[3]) * 255;
    let top_color = u64::from(top[3]) * (255 - u64::from(tint[3]));
    let uncovered = FULL - top_owner - top_color;
    let base_owner = u64::from(owner[3]) * 255 * uncovered;
    let base_color = u64::from(base[3]) * (255 - u64::from(owner[3])) * uncovered;
    let top_owner = top_owner * FULL;
    let top_color = top_color * FULL;
    let owner_coverage = top_owner + base_owner;
    let color_coverage = top_color + base_color;
    for (channel, top) in base[..3].iter_mut().zip(top) {
        *channel = rounded_ratio(
            u64::from(top) * top_color + u64::from(*channel) * base_color,
            color_coverage,
        );
    }
    // The mask is applied over straight RGBA later. Divide literal alpha by
    // the portion of the pixel left for colour after applying the mask.
    base[3] = rounded_ratio(color_coverage * 255, FULL * FULL - owner_coverage);
    *owner = [
        rounded_ratio(
            u64::from(tint[0]) * top_owner + u64::from(owner[0]) * base_owner,
            owner_coverage,
        ),
        0,
        0,
        rounded_ratio(owner_coverage, 255 * FULL),
    ];
}

fn rounded_ratio(numerator: u64, denominator: u64) -> u8 {
    ((numerator + denominator / 2) / denominator.max(1)) as u8
}

#[cfg(test)]
mod tests;
