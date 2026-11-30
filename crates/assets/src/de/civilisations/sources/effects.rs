use super::*;
use crate::{
    de::{unit_catalog::particles, unit_frames},
    pack::atlas::Planes,
};

pub(super) struct Effects {
    pub(super) sheets: Vec<particles::ParticleFrames>,
    pub(super) placements: Vec<(usize, [i32; 2])>,
}
pub(super) struct EffectDecoder {
    sheets: Vec<unit_frames::Decoder>,
}

impl Effects {
    pub(super) fn load(install: &Path, placements: Vec<(String, [i32; 2])>) -> Result<Self, Error> {
        let mut sheets = Vec::new();
        let mut positions = Vec::new();
        let mut lookup = BTreeMap::new();
        for (name, offset) in placements {
            let index = if let Some(&index) = lookup.get(&name) {
                index
            } else {
                let sheet = particles::read(install, &name, [0, 0])?;
                let index = sheets.len();
                sheets.push(sheet);
                lookup.insert(name, index);
                index
            };
            positions.push((index, offset));
        }
        Ok(Self {
            sheets,
            placements: positions,
        })
    }

    pub(super) fn hash(&self, install: &Path, hash: &mut blake3::Hasher) -> Result<(), Error> {
        for sheet in &self.sheets {
            hash.update(sheet.sheet.hash(install)?.as_bytes());
        }
        for (index, [x, y]) in &self.placements {
            hash.update(&(*index as u64).to_le_bytes());
            hash.update(&x.to_le_bytes());
            hash.update(&y.to_le_bytes());
        }
        Ok(())
    }

    pub(super) fn decoder(&self, install: &Path) -> Result<EffectDecoder, Error> {
        let sheets = self
            .sheets
            .iter()
            .map(|sheet| unit_frames::Decoder::particle(install, &sheet.sheet))
            .collect::<Result<_, _>>()?;
        Ok(EffectDecoder { sheets })
    }

    pub(super) fn render(
        &self,
        decoder: &mut EffectDecoder,
        clip: &NativeAnimation,
        frame: usize,
        planes: &mut Vec<Planes>,
    ) -> Result<(), Error> {
        let stride = usize::from(clip.frames);
        let row = frame / stride;
        let source_phase = clip.source_phase((frame % stride) as u16);
        let clock = f32::from(source_phase) * clip.frame_seconds;
        for &(index, offset) in &self.placements {
            let sheet = &self.sheets[index];
            let phase = ((clock / sheet.seconds) as usize).min(usize::from(sheet.frames) - 1);
            let heading = row * usize::from(sheet.angles) / usize::from(clip.rows);
            let index_in_sheet = heading * usize::from(sheet.frames) + phase;
            let mut native = decoder.sheets[index].frame(index_in_sheet)?;
            native.hotspot_x -= offset[0];
            native.hotspot_y -= offset[1];
            planes.push(native);
        }
        Ok(())
    }
}
