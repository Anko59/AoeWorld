//! Bounded common DE unit animation fields, shared by every spawned unit kind.
use super::reader::Reader;
use crate::{Error, invalid};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
mod building;
mod tasks;
pub use building::{Annex, Building, Damage};
pub fn disabled(bytes: &[u8]) -> Result<BTreeSet<i16>, Error> {
    tasks::disabled(bytes)
}

#[derive(Clone, Debug, Serialize)]
pub struct Unit {
    pub id: i16,
    pub name: String,
    /// Genie unit class (15 tree, 11 miscellaneous, 9 prey, 38 bird, ...).
    pub class: i16,
    pub icon: i16,
    pub standing: i16,
    pub dying: i16,
    pub dead: i16,
    pub walking: i16,
    pub running: i16,
    pub attack: i16,
    pub projectile: i16,
    pub speed: f32,
    pub work_rate: f32,
    pub projectile_arc: Option<f32>,
    pub work: i16,
    pub carrying: i16,
    pub release: i16,
    pub footprint: [f32; 2],
    pub damage: Vec<Damage>,
    pub building: Option<Building>,
}
fn parse(bytes: &[u8], at: usize, id: i16) -> Result<Unit, Error> {
    let mut r = Reader::new(bytes, at);
    let kind = r.u8()?;
    if !matches!(kind, 10 | 20 | 25 | 30 | 40 | 50 | 60 | 70 | 80) || r.i16()? != id {
        return Err(r.fail("unit identity"));
    }
    r.skip(8)?; // language name and creation strings
    let class = r.i16()?;
    let standing = r.i16()?;
    r.skip(2)?;
    let dying = r.i16()?;
    r.pos = at + 29;
    let footprint = [r.f32()? * 2.0, r.f32()? * 2.0];
    if footprint
        .iter()
        .any(|n| !n.is_finite() || *n < 0.0 || *n > 128.0)
    {
        return Err(r.fail("unit footprint"));
    }
    r.pos = at + 45;
    let dead = r.i16()?;
    r.pos = at + 51;
    let icon = r.i16()?;
    r.pos = at + 157;
    let count = usize::from(r.u8()?);
    r.bounded(count, 32, "damage graphics")?;
    let mut damage = Vec::new();
    for _ in 0..count {
        let graphic = r.i16()?;
        let percent = i16::from(r.u8()?);
        r.skip(1)?; // Obsolete apply-mode slot, separate from the threshold.
        damage.push(Damage {
            graphic,
            percent,
            mode: r.u8()?,
        });
    }
    r.skip(22)?;
    if r.u16()? != 0x0a60 {
        return Err(r.fail("unit name marker"));
    }
    let n = usize::from(r.u16()?);
    r.bounded(n, 256, "unit name")?;
    let name = std::str::from_utf8(r.take(n)?)
        .map_err(|_| invalid("DE unit", at, "unit name"))?
        .to_owned();
    if name.is_empty() || r.i16()? != id || r.i16()? < 0 {
        return Err(r.fail("unit copy identity"));
    }
    let mut unit = Unit {
        id,
        name,
        class,
        icon,
        standing,
        dying,
        dead,
        walking: -1,
        running: -1,
        attack: -1,
        projectile: -1,
        speed: 0.0,
        work_rate: 0.0,
        projectile_arc: None,
        work: -1,
        carrying: -1,
        release: 0,
        footprint,
        damage,
        building: None,
    };
    if kind < 30 {
        return Ok(unit);
    }
    unit.speed = r.f32()?;
    unit.walking = r.i16()?;
    unit.running = r.i16()?;
    r.skip(37)?;
    if kind < 40 {
        return Ok(unit);
    }
    r.skip(6)?;
    unit.work_rate = r.f32()?;
    let drops = usize::from(r.u16()?);
    r.bounded(drops, 64, "drop sites")?;
    r.skip(drops * 2 + 14)?;
    let tasks = usize::from(r.u16()?);
    r.bounded(tasks, 256, "unit tasks")?;
    for _ in 0..tasks {
        let task = r.take(69)?;
        let graphic = |at| i16::from_le_bytes([task[at], task[at + 1]]);
        if unit.work < 0 {
            unit.work = if graphic(51) >= 0 {
                graphic(51)
            } else {
                graphic(49)
            };
        }
        if unit.carrying < 0 {
            unit.carrying = graphic(53);
        }
    }
    if kind < 50 {
        return Ok(unit);
    }
    r.skip(2)?;
    for _ in 0..2 {
        let n = usize::from(r.u16()?);
        r.bounded(n, 64, "combat entries")?;
        r.skip(n * 4)?;
    }
    r.skip(6 + 12)?;
    unit.projectile = r.i16()?;
    r.skip(3)?;
    unit.release = r.i16()?;
    r.skip(13 + 4 + 4)?;
    unit.attack = r.i16()?;
    if kind == 60 {
        r.skip(32 + 5)?;
        let arc = r.f32()?;
        if !arc.is_finite() {
            return Err(r.fail("projectile arc"));
        }
        unit.projectile_arc = Some(arc);
    }
    if kind == 80 {
        unit.building = Some(building::parse(&mut r)?);
    }
    Ok(unit)
}
/// Every validated unit record, first occurrence (Gaia) per id, for local
/// inventories. Records are found by the same validated layout as `find`.
pub fn all(bytes: &[u8]) -> Result<BTreeMap<i16, Unit>, Error> {
    if bytes.get(..8) != Some(b"VER 8.9\0") {
        return Err(invalid("DE unit", 0, "unsupported version"));
    }
    let mut found = BTreeMap::new();
    for (at, head) in bytes.windows(3).enumerate() {
        if !matches!(head[0], 10 | 20 | 25 | 30 | 40 | 50 | 60 | 70 | 80) {
            continue;
        }
        let id = i16::from_le_bytes([head[1], head[2]]);
        if id >= 0
            && !found.contains_key(&id)
            && let Ok(unit) = parse(bytes, at, id)
        {
            found.insert(id, unit);
        }
    }
    Ok(found)
}

/// First validated civilization record, plus every referenced corpse record.
pub fn find(bytes: &[u8], ids: &[i16]) -> Result<BTreeMap<i16, Unit>, Error> {
    if bytes.get(..8) != Some(b"VER 8.9\0") || ids.len() > 256 {
        return Err(invalid("DE unit", 0, "unsupported selection"));
    }
    let mut wanted: BTreeSet<_> = ids.iter().copied().collect();
    let mut found = BTreeMap::new();
    for _ in 0..16 {
        let mut remaining = wanted.iter().filter(|id| !found.contains_key(*id)).count();
        if remaining == 0 {
            break;
        }
        let previous = found.len();
        for (at, head) in bytes.windows(3).enumerate() {
            if !matches!(head[0], 10 | 20 | 25 | 30 | 40 | 50 | 60 | 70 | 80) {
                continue;
            }
            let id = i16::from_le_bytes([head[1], head[2]]);
            if wanted.contains(&id)
                && !found.contains_key(&id)
                && let Ok(unit) = parse(bytes, at, id)
            {
                found.insert(id, unit);
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
            }
        }
        for unit in found.values() {
            if let Some(b) = &unit.building {
                wanted.extend(b.annexes.iter().map(|a| a.unit));
            }
            if unit.dead >= 0 {
                wanted.insert(unit.dead);
            }
        }
        if found.len() == previous {
            break;
        }
        if wanted.len() > 512 {
            return Err(invalid("DE unit", 0, "corpse references exceed bound"));
        }
    }
    let shared = tasks::find(
        bytes,
        ids.iter().copied().max().unwrap_or(0).max(0) as usize + 1,
    )?;
    for unit in found.values_mut() {
        if let Some(&(work, carry)) = shared.get(&unit.id) {
            if unit.work < 0 {
                unit.work = work;
            }
            if unit.carrying < 0 {
                unit.carrying = carry;
            }
        }
    }
    for id in ids {
        if !found.contains_key(id) {
            return Err(invalid("DE unit", 0, format!("missing unit {id}")));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
