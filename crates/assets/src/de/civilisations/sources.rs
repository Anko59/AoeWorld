use super::invalid;
use crate::de::{unit_catalog::Selected, unit_frames};
mod effects;
#[cfg(test)]
mod tests;
use crate::{
    Error,
    catalog::civilisations::NativeAnimation,
    dat::{
        de_civ::{Dat, Graphic},
        de_survey::graphics::{Animation, Part},
    },
};
use effects::{EffectDecoder, Effects};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::Path,
};

pub(super) struct SourceCatalog<'a, B> {
    dat: &'a Dat<B>,
    graphics: &'a Path,
    install: &'a Path,
    files: BTreeMap<i32, String>,
    cells: BTreeMap<String, u16>,
}

pub(super) struct Source {
    selected: Option<Selected>,
    effects: Effects,
    pub(super) animation: NativeAnimation,
}

pub(super) struct Decoder {
    sld: Option<unit_frames::Decoder>,
    effects: EffectDecoder,
}

fn align_pitch(layer: &mut Animation, frames: u16, angles: u16, seconds: f32) {
    if angles > 1 && layer.angles == angles && layer.frames == frames && layer.seconds == 0.0 {
        layer.seconds = seconds;
    }
}

impl Source {
    // A burning arrow overlays a timed flame on an untimed shaft. Both
    // sheets index the same pitch cells. Without a common clock the layer
    // compositor holds the shaft at cell zero for the entire flight.
    pub(super) fn align_pitch_layers(&mut self) {
        if let Some(source) = &mut self.selected {
            for part in &mut source.parts {
                align_pitch(
                    &mut part.animation,
                    source.frames,
                    source.angles,
                    source.seconds,
                );
            }
        }
    }

    pub(super) fn hash(&self, install: &Path) -> Result<String, Error> {
        let mut hash = blake3::Hasher::new();
        if let Some(sld) = &self.selected {
            hash.update(unit_frames::hash(install, sld)?.as_bytes());
        }
        self.effects.hash(install, &mut hash)?;
        Ok(hash.finalize().to_hex().to_string())
    }

    pub(super) fn decoder(&self, install: &Path) -> Result<Decoder, Error> {
        Ok(Decoder {
            sld: self
                .selected
                .as_ref()
                .map(|sld| unit_frames::Decoder::new(install, sld))
                .transpose()?,
            effects: self.effects.decoder(install)?,
        })
    }

    pub(super) fn frame(
        &self,
        decoder: &mut Decoder,
        i: usize,
    ) -> Result<crate::pack::atlas::Planes, Error> {
        let mut planes = Vec::new();
        if let Some((source, sld)) = self.selected.as_ref().zip(decoder.sld.as_mut()) {
            let stride = usize::from(self.animation.frames);
            let original_stride = usize::from(source.frames);
            let original_rows = usize::from(source.angles);
            let row = i / stride * original_rows / usize::from(self.animation.rows);
            let phase = usize::from(self.animation.source_phase((i % stride) as u16));
            planes.push(sld.frame(row * original_stride + phase)?);
        }
        self.effects
            .render(&mut decoder.effects, &self.animation, i, &mut planes)?;
        if planes.len() == 1 {
            planes
                .pop()
                .ok_or_else(|| invalid("DE civilisation art", i, "empty animation cell"))
        } else {
            unit_frames::merge(&planes)
        }
    }
}

impl<'a, B: AsRef<[u8]>> SourceCatalog<'a, B> {
    pub(super) fn new(dat: &'a Dat<B>, install: &'a Path, graphics: &'a Path) -> Self {
        let mut files = BTreeMap::new();
        for g in dat.graphics.iter().flatten().filter(|g| g.sprite >= 0) {
            if let Some(file) = file(graphics, &g.file) {
                files.entry(g.sprite).or_insert(file);
            }
        }
        Self {
            dat,
            install,
            graphics,
            files,
            cells: BTreeMap::new(),
        }
    }

    pub(super) fn resolve(
        &mut self,
        id: u16,
        samples: u16,
        assembly: Option<&[super::architecture::Root]>,
    ) -> Result<Option<Source>, Error> {
        let mut parts = Vec::new();
        let mut particles = Vec::new();
        for &(root, offset) in assembly.unwrap_or(&[(id, [0, 0])]) {
            self.walk(
                root,
                offset,
                &mut BTreeSet::new(),
                &mut parts,
                &mut particles,
            )?;
        }
        let effects = Effects::load(self.install, particles)?;
        if parts.is_empty() {
            let Some(sheet) = effects.sheets.first() else {
                return Ok(None);
            };
            let frames = sheet.frames.min(samples);
            return Ok(Some(Source {
                animation: NativeAnimation {
                    id,
                    frames,
                    source_frames: sheet.frames,
                    rows: sheet.angles.min(16) as u8,
                    frame_seconds: sheet.seconds,
                    replay_seconds: 0.0,
                    scale: 2,
                },
                selected: None,
                effects,
            }));
        }
        let mut seen = BTreeSet::new();
        parts.retain(|p| seen.insert((p.animation.file.clone(), p.x, p.y)));
        parts.sort_by_key(|p| p.layer);
        let master = parts
            .iter()
            .filter(|p| p.animation.frames > 1 && p.animation.seconds > 0.0)
            .min_by(|a, b| a.animation.seconds.total_cmp(&b.animation.seconds))
            .unwrap_or(&parts[0]);
        let (frames, timing, replay) = (
            master.animation.frames,
            master.animation.seconds,
            master.animation.replay_delay,
        );
        let rows = parts.iter().map(|p| p.animation.angles).max().unwrap_or(1);
        let scale = if master.animation.file.ends_with("_x2") {
            2
        } else {
            1
        };
        for part in &parts {
            if part.animation.angles != 1 && part.animation.angles != rows {
                return Err(invalid(
                    "DE civilisation art",
                    usize::from(id),
                    "delta layers have incompatible facing counts",
                ));
            }
        }
        let cells = frames.checked_mul(rows).ok_or_else(|| {
            invalid(
                "DE civilisation art",
                usize::from(id),
                "animation cell limit",
            )
        })?;
        let rendered = frames.min(samples);
        Ok(Some(Source {
            animation: NativeAnimation {
                id,
                frames: rendered,
                source_frames: frames,
                rows: rows.min(16) as u8,
                frame_seconds: timing,
                replay_seconds: replay,
                scale,
            },
            selected: Some(Selected {
                unit: -1,
                icon: -1,
                pose: 0,
                graphic: i16::try_from(id).unwrap_or(-1),
                sprite: u32::from(id),
                file: format!("civ-{id}"),
                frames,
                angles: rows,
                cells,
                seconds: timing,
                replay,
                terminal: false,
                parts,
                particle: None,
            }),
            effects,
        }))
    }

    fn walk(
        &mut self,
        id: u16,
        offset: [i32; 2],
        visited: &mut BTreeSet<u16>,
        output: &mut Vec<Part>,
        particles: &mut Vec<(String, [i32; 2])>,
    ) -> Result<(), Error> {
        if visited.len() >= 32
            || !visited.insert(id)
            || output.len() >= 32
            || particles.len() >= 128
        {
            return Err(invalid(
                "DE civilisation art",
                usize::from(id),
                "cyclic or oversized graphic deltas",
            ));
        }
        let g = self
            .dat
            .graphics
            .get(usize::from(id))
            .and_then(Option::as_ref)
            .ok_or_else(|| {
                invalid(
                    "DE civilisation art",
                    usize::from(id),
                    "missing graphic record",
                )
            })?;
        if !g.particle.is_empty() {
            particles.push((g.particle.clone(), offset));
        }
        let path = file(self.graphics, &g.file).or_else(|| {
            (g.file.ends_with("_x1") || g.file.ends_with("_x2"))
                .then(|| self.files.get(&g.sprite).cloned())
                .flatten()
        });
        if let Some(path) = path {
            let animation = self.animation(id, &path, g)?;
            output.push(Part {
                animation,
                graphic: i16::try_from(id).unwrap_or(-1),
                x: offset[0],
                y: offset[1],
                layer: g.layer,
            });
        } else if (g.file.ends_with("_x1") || g.file.ends_with("_x2"))
            && g.sprite >= 0
            && g.particle.is_empty()
        {
            return Err(invalid(
                "DE civilisation art",
                usize::from(id),
                format!("missing SLD for sprite {}", g.sprite),
            ));
        }
        for delta in &g.deltas {
            if let Ok(target) = u16::try_from(delta.graphic_id) {
                self.walk(
                    target,
                    [
                        offset[0] + i32::from(delta.offset_x),
                        offset[1] + i32::from(delta.offset_y),
                    ],
                    visited,
                    output,
                    particles,
                )?;
            }
        }
        visited.remove(&id);
        Ok(())
    }

    fn animation(&mut self, id: u16, path: &str, g: &Graphic) -> Result<Animation, Error> {
        let count = if let Some(&count) = self.cells.get(path) {
            count
        } else {
            let mut header = [0; 8];
            File::open(self.graphics.join(format!("{path}.sld")))?.read_exact(&mut header)?;
            if header[..6] != [83, 76, 68, 88, 4, 0] {
                return Err(invalid(
                    "DE civilisation art",
                    usize::from(id),
                    "invalid SLD header",
                ));
            }
            let count = u16::from_le_bytes([header[6], header[7]]);
            self.cells.insert(path.to_owned(), count);
            count
        };
        let (frames, angles) = animation_layout(g.frames, g.angles, count)
            .filter(|_| valid_timing(g.seconds_per_frame, g.replay_delay))
            .ok_or_else(|| {
                invalid(
                    "DE civilisation art",
                    usize::from(id),
                    "invalid native cells or timing",
                )
            })?;
        Ok(Animation {
            sprite: g.sprite,
            file: path.to_owned(),
            frames,
            angles,
            seconds: g.seconds_per_frame,
            replay_delay: g.replay_delay,
        })
    }
}

fn animation_layout(declared: u16, angles: u16, cells: u16) -> Option<(u16, u16)> {
    let mut frames = declared.max(1);
    // Some DE collapse records declare a longer terminal animation than
    // their single-direction SLD actually stores. Its real frames are whole.
    if angles <= 1 {
        frames = frames.min(cells);
    }
    if frames == 0 {
        return None;
    }
    let rows = angles.clamp(1, (cells / frames).max(1));
    (rows <= 64 && u32::from(rows) * u32::from(frames) <= u32::from(cells))
        .then_some((frames, rows))
}

fn valid_timing(seconds: f32, replay: f32) -> bool {
    (0.0..=60.0).contains(&seconds) && (0.0..=60.0).contains(&replay)
}

fn file(directory: &Path, stem: &str) -> Option<String> {
    let base = stem
        .strip_suffix("_x1")
        .or_else(|| stem.strip_suffix("_x2"))?;
    if base.is_empty()
        || base.len() > 160
        || !base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    ["x1", "x2"]
        .into_iter()
        .map(|scale| format!("{base}_{scale}"))
        .find(|file| directory.join(format!("{file}.sld")).is_file())
}
