//! Sequential, bounded reader for the installed DE VER 8.9 DAT.
mod layout;
#[cfg(test)]
mod tests;
mod units;

use super::de_survey::{Effect, debug, inflate, read_effect};
use super::reader::Reader;
use crate::Error;
use serde::Serialize;
#[cfg(test)]
pub(crate) use tests::fixture;
pub use units::{Combat, Unit};

pub const DAT_PATH: &str = "resources/_common/dat/empires2_x2_p1.dat";
const VERSION: &[u8; 8] = b"VER 8.9\0";

#[derive(Debug, Serialize)]
pub struct Civ {
    pub name: String,
    pub tree_effect: i16,
    pub team_effect: i16,
    pub icon_set: u8,
    pub resources: Vec<f32>,
    unit_offsets: Vec<Option<usize>>,
}

impl Civ {
    pub fn unit_slots(&self) -> usize {
        self.unit_offsets.len()
    }

    pub fn unit_count(&self) -> usize {
        self.unit_offsets.iter().flatten().count()
    }
}

#[derive(Debug, Serialize)]
pub struct Tech {
    pub name: String,
    pub civ: i16,
    pub requires: Vec<i16>,
    pub required_count: u16,
    pub cost: [super::Cost; 3],
    pub full_tech_mode: i16,
    pub language_name: i32,
    pub language_description: i32,
    pub effect: i16,
    pub kind: i16,
    pub icon: i16,
    pub repeatable: u8,
    pub locations: Vec<Location>,
}

#[derive(Debug, Serialize)]
pub struct Location {
    pub building: i16,
    pub time: i16,
    pub button: u8,
    pub hotkey: i32,
}

#[derive(Debug, Serialize)]
pub struct Graphic {
    pub file: String,
    pub particle: String,
    pub sprite: i32,
    pub layer: u8,
    pub frames: u16,
    pub angles: u16,
    pub seconds_per_frame: f32,
    pub replay_delay: f32,
    pub mirror_mode: u8,
    pub deltas: Vec<super::GraphicDelta>,
    /// Wwise events of its cues, at any frame or angle.
    #[serde(skip)]
    pub sounds: std::collections::BTreeSet<u32>,
}

pub struct Dat<B> {
    bytes: B,
    pub civs: Vec<Civ>,
    pub effects: Vec<Effect>,
    pub techs: Vec<Tech>,
    pub graphics: Vec<Option<Graphic>>,
    shared_tasks: Vec<Option<usize>>,
    pub connections: layout::Connections,
}

impl<B: AsRef<[u8]>> Dat<B> {
    /// Resolve the unit in the specified civilisation, never via a global name scan.
    pub fn unit(&self, civ: usize, id: usize) -> Result<Option<Unit>, Error> {
        let Some(&Some(offset)) = self.civs.get(civ).and_then(|c| c.unit_offsets.get(id)) else {
            return Ok(None);
        };
        let bytes = self.bytes.as_ref();
        let mut r = Reader::new(bytes, offset);
        let mut unit = units::unit(&mut r, id, true)?;
        if let Some(&Some(at)) = self.shared_tasks.get(id) {
            unit.shared_tasks = units::tasks(&mut Reader::new(bytes, at), true)?;
        }
        Ok(Some(unit))
    }
}

pub fn decode(compressed: &[u8]) -> Result<Dat<Vec<u8>>, Error> {
    parse(inflate(compressed)?)
}

/// Decode an already inflated DAT without copying it.
pub fn decode_inflated(bytes: &[u8]) -> Result<Dat<&[u8]>, Error> {
    parse(bytes)
}

fn parse<B: AsRef<[u8]>>(bytes: B) -> Result<Dat<B>, Error> {
    let raw = bytes.as_ref();
    let mut r = Reader::new(raw, 0);
    if r.take(8)? != VERSION {
        return Err(r.fail("the roster reader supports only DE VER 8.9"));
    }
    let graphics = layout::graphics(&mut r)?;
    layout::skip_environment(&mut r)?;
    let effects = (0..count32(&mut r, 8192, "effects")?)
        .map(|_| read_effect(&mut r))
        .collect::<Result<Vec<_>, _>>()?;
    let shared_tasks = (0..count32(&mut r, 32768, "shared task headers")?)
        .map(|_| match r.u8()? {
            0 => Ok(None),
            1 => {
                let at = r.pos;
                units::tasks(&mut r, false)?;
                Ok(Some(at))
            }
            _ => Err(r.fail("invalid unit header presence flag")),
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let civs = (0..count16(&mut r, 128, "civilisations")?)
        .map(|_| civ(&mut r, effects.len()))
        .collect::<Result<Vec<_>, _>>()?;
    if civs.is_empty() {
        return Err(r.fail("missing civilisations"));
    }
    let techs = (0..count16(&mut r, 8192, "technologies")?)
        .map(|_| tech(&mut r, civs.len(), effects.len()))
        .collect::<Result<Vec<_>, _>>()?;
    if techs
        .iter()
        .flat_map(|t| &t.requires)
        .any(|&id| !valid(id, techs.len()))
    {
        return Err(r.fail("invalid technology prerequisite"));
    }
    let connections = layout::connections(&mut r)?;
    if r.pos != raw.len() {
        return Err(r.fail("trailing DAT data"));
    }
    Ok(Dat {
        bytes,
        civs,
        effects,
        techs,
        graphics,
        shared_tasks,
        connections,
    })
}

fn civ(r: &mut Reader<'_>, effects: usize) -> Result<Civ, Error> {
    let _player_type = r.u8()?;
    let name = debug(r)?;
    let n = count16(r, 2048, "civilisation resources")?;
    let tree_effect = r.i16()?;
    let team_effect = r.i16()?;
    if !valid(tree_effect, effects) || !valid(team_effect, effects) {
        return Err(r.fail("invalid civilisation effect reference"));
    }
    let resources = (0..n).map(|_| finite(r)).collect::<Result<Vec<_>, _>>()?;
    let icon_set = r.u8()?;
    let pointers = presence(r, "unit slots")?;
    let mut unit_offsets = Vec::with_capacity(pointers.len());
    for (slot, present) in pointers.into_iter().enumerate() {
        let offset = if present {
            let at = r.pos;
            units::unit(r, slot, false)?;
            Some(at)
        } else {
            None
        };
        unit_offsets.push(offset);
    }
    Ok(Civ {
        name,
        tree_effect,
        team_effect,
        icon_set,
        resources,
        unit_offsets,
    })
}

fn tech(r: &mut Reader<'_>, civs: usize, effects: usize) -> Result<Tech, Error> {
    let requires = (0..6).map(|_| r.i16()).collect::<Result<Vec<_>, _>>()?;
    let cost = [cost(r)?, cost(r)?, cost(r)?];
    let required_count = r.u16()?;
    let civ = r.i16()?;
    let full_tech_mode = r.i16()?;
    let language_name = r.i32()?;
    let language_description = r.i32()?;
    let effect = r.i16()?;
    let kind = r.i16()?;
    let icon = r.i16()?;
    r.skip(8)?; // help and tech-tree string IDs
    let name = debug(r)?;
    let repeatable = r.u8()?;
    let locations = (0..count16(r, 32, "research locations")?)
        .map(|_| {
            Ok(Location {
                building: r.i16()?,
                time: r.i16()?,
                button: r.u8()?,
                hotkey: r.i32()?,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    if !valid(civ, civs) || !valid(effect, effects) || required_count > 6 {
        return Err(r.fail(format!("invalid research references for {name:?}")));
    }
    Ok(Tech {
        name,
        civ,
        requires,
        required_count,
        cost,
        full_tech_mode,
        language_name,
        language_description,
        effect,
        kind,
        icon,
        repeatable,
        locations,
    })
}

fn cost(r: &mut Reader<'_>) -> Result<super::Cost, Error> {
    Ok(super::Cost {
        resource: r.i16()?,
        amount: r.i16()?,
        enabled: i16::from(r.u8()?),
    })
}

fn valid(id: i16, n: usize) -> bool {
    id == -1 || usize::try_from(id).is_ok_and(|i| i < n)
}

fn presence(r: &mut Reader<'_>, what: &str) -> Result<Vec<bool>, Error> {
    let count = count16(r, 32768, what)?;
    Ok(r.take(count * 4)?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| *p != [0; 4])
        .collect())
}

fn count16(r: &mut Reader<'_>, max: usize, what: &str) -> Result<usize, Error> {
    let n = usize::from(r.u16()?);
    r.bounded(n, max, what)
}

fn count32(r: &mut Reader<'_>, max: usize, what: &str) -> Result<usize, Error> {
    let n = r.i32()? as usize;
    r.bounded(n, max, what)
}

fn finite(r: &mut Reader<'_>) -> Result<f32, Error> {
    let x = r.f32()?;
    if !x.is_finite() {
        return Err(r.fail("non-finite DAT field"));
    }
    Ok(x)
}
