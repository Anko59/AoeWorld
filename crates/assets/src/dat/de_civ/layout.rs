//! Layout of the tables before the roster and the trailing connections graph.
use super::*;
use std::collections::BTreeSet;

pub(super) fn graphics(r: &mut Reader<'_>) -> Result<Vec<Option<Graphic>>, Error> {
    let restrictions = count16(r, 512, "terrain restrictions")?;
    let terrains = count16(r, 512, "terrain restriction columns")?;
    r.skip(restrictions * (8 + terrains * 20))?;
    let colours = count16(r, 256, "colours")?;
    r.skip(colours * 36)?;
    let sounds = count16(r, 8192, "sounds")?;
    for _ in 0..sounds {
        r.skip(4)?;
        let items = count16(r, 4096, "sound items")?;
        r.skip(6)?;
        for _ in 0..items {
            debug(r)?;
            r.skip(10)?;
        }
    }
    presence(r, "graphic slots")?
        .into_iter()
        .enumerate()
        .map(|(id, present)| present.then(|| graphic(r, id)).transpose())
        .collect()
}

fn graphic(r: &mut Reader<'_>, id: usize) -> Result<Graphic, Error> {
    debug(r)?; // debug label
    let file = debug(r)?;
    let particle = debug(r)?;
    let sprite = r.i32()?;
    r.skip(2)?;
    let layer = r.u8()?;
    r.skip(11)?;
    let delta_count = count16(r, 512, "graphic deltas")?;
    r.skip(2)?; // legacy sound group
    let mut sounds = BTreeSet::from([r.i32()?.cast_unsigned()]);
    let angle_sounds = r.u8()? != 0;
    let frames = r.u16()?;
    let angles = r.u16()?;
    r.bounded(usize::from(angles), 256, "graphic angles")?;
    r.skip(4)?;
    let seconds_per_frame = finite(r)?;
    let replay_delay = finite(r)?;
    r.skip(1)?;
    if usize::from(r.u16()?) != id {
        return Err(r.fail(format!("graphic record does not match slot {id}")));
    }
    let mirror_mode = r.u8()?;
    r.skip(1)?;
    let mut deltas = Vec::with_capacity(delta_count);
    for _ in 0..delta_count {
        let graphic_id = r.i16()?;
        r.skip(6)?;
        deltas.push(super::super::GraphicDelta {
            graphic_id,
            offset_x: r.i16()?,
            offset_y: r.i16()?,
            display_angle: r.i16()?,
        });
        r.skip(2)?;
    }
    if angle_sounds {
        // Up to three cues for each angle: frame, legacy group, event.
        for _ in 0..usize::from(angles) * 3 {
            r.skip(4)?;
            sounds.insert(r.i32()?.cast_unsigned());
        }
    }
    sounds.remove(&0);
    Ok(Graphic {
        file,
        particle,
        sprite,
        layer,
        frames,
        angles,
        seconds_per_frame,
        replay_delay,
        mirror_mode,
        deltas,
        sounds,
    })
}

pub(super) fn skip_environment(r: &mut Reader<'_>) -> Result<(), Error> {
    const TILE_TYPES: usize = 19;
    const TERRAIN_SLOTS: usize = 200;
    const TERRAIN_UNIT_SLOTS: usize = 30;
    r.skip(24 + TILE_TYPES * 6 + 2)?;
    for _ in 0..TERRAIN_SLOTS {
        r.skip(8)?;
        debug(r)?;
        debug(r)?;
        r.skip(28)?;
        debug(r)?;
        r.skip(30 + TILE_TYPES * 6 + 6 + TERRAIN_UNIT_SLOTS * 7 + 4)?;
    }
    r.skip(63)?;
    let maps = count32(r, 4096, "random maps")?;
    r.skip(4)?; // runtime pointer
    for _ in 0..2 * maps {
        r.skip(40)?; // map ID and fixed settings
        for (label, width) in [
            ("lands", 44),
            ("terrains", 24),
            ("units", 44),
            ("elevations", 24),
        ] {
            let count = count32(r, 32768, label)?;
            r.skip(4 + count * width)?; // runtime pointer and entries
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Connections {
    pub ages: Vec<i32>,
    pub buildings: Vec<i32>,
    pub units: Vec<i32>,
    pub techs: Vec<i32>,
}

pub(super) fn connections(r: &mut Reader<'_>) -> Result<Connections, Error> {
    r.skip(28)?; // global time slice and kill/raze counters
    let ages = usize::from(r.u8()?);
    let buildings = usize::from(r.u8()?);
    let units = count16(r, 8192, "unit connections")?;
    let techs = usize::from(r.u8()?);
    r.skip(4)?; // total groups
    Ok(Connections {
        ages: connection_group(r, ages, 0, 26)?,
        buildings: connection_group(r, buildings, 0, 19)?,
        units: (0..units)
            .map(|_| {
                let id = r.i32()?;
                r.skip(1 + 4 + 84 + 4)?;
                skip_ids(r)?;
                r.skip(16)?;
                Ok(id)
            })
            .collect::<Result<Vec<_>, Error>>()?,
        techs: connection_group(r, techs, 4, 12)?,
    })
}

fn connection_group(
    r: &mut Reader<'_>,
    n: usize,
    prefix: usize,
    suffix: usize,
) -> Result<Vec<i32>, Error> {
    (0..n)
        .map(|_| {
            let id = r.i32()?;
            r.skip(1 + prefix)?; // status and optional parent building
            for _ in 0..3 {
                skip_ids(r)?;
            }
            r.skip(84 + suffix)?; // connection groups and row-specific metadata
            Ok(id)
        })
        .collect()
}

fn skip_ids(r: &mut Reader<'_>) -> Result<(), Error> {
    let ids = usize::from(r.u8()?);
    r.skip(ids * 4)
}
