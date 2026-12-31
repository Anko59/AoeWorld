//! Species identity and human-readable names are authored. All game values
//! come from that object's Gaia record in the same DAT as the native poses.
use crate::catalog::units::{NAMED_SLOTS, wildlife::AnimalClip};
use crate::dat::{de_civ, de_survey::graphics::Graphic};
use crate::{Error, invalid};
use aoe_core::AnimalKind;
use std::collections::BTreeMap;

const PATH: &str = "local-assets/wildlife.json";

fn number(value: f32, scale: f32) -> Result<u16, Error> {
    let fixed = value * scale;
    if !(0.0..=f32::from(u16::MAX)).contains(&fixed) || (fixed - fixed.round()).abs() > 0.001 {
        return Err(invalid("DE animal", 0, "unrepresentable fixed-point field"));
    }
    Ok(fixed.round() as u16)
}

pub(super) fn roster(bytes: &[u8], regenerate: bool) -> Result<(), Error> {
    let dat = de_civ::decode_inflated(bytes)?;
    let mut rows = Vec::new();
    for species in AnimalKind::ALL {
        let rules = species.rules();
        let id = usize::from(rules.native_id);
        let unit = dat
            .unit(0, id)?
            .ok_or_else(|| invalid("DE animal", id, "missing Gaia unit"))?;
        let combat = unit
            .combat
            .ok_or_else(|| invalid("DE animal", id, "missing combat"))?;
        let speed = unit
            .speed
            .ok_or_else(|| invalid("DE animal", id, "missing speed"))?;
        let food = unit
            .resource_storage
            .iter()
            .find(|r| r.0 == 0)
            .map_or(0.0, |r| r.1);
        let attack = combat.attacks.iter().find(|a| a.0 == 4).map_or(0, |a| a.1);
        let values = [
            i32::from(unit.class),
            i32::from(unit.hp),
            i32::from(number(food, 1.0)?),
            i32::from(attack),
            i32::from(number(speed, 1000.0)?),
            i32::from(number(unit.los, 1.0)?),
            i32::from(number(combat.reload, 100.0)?),
            i32::from(number(unit.resource_decay, 1000.0)?),
        ];
        if !matches!(unit.class, 9 | 10 | 58) || unit.hp <= 0 || attack < 0 {
            return Err(invalid(
                "DE animal",
                id,
                "invalid animal class, health or attack",
            ));
        }
        let current = [
            i32::from(rules.class),
            i32::from(rules.hp),
            i32::from(rules.food),
            i32::from(rules.attack),
            i32::from(rules.speed_milli),
            i32::from(rules.los_tiles),
            rules.attack_period_centiseconds as i32,
            i32::from(rules.decay_milli),
        ];
        if !regenerate && values != current {
            return Err(invalid(
                "DE animal",
                id,
                "DAT differs from the rules in core economy_kinds/wildlife.rs",
            ));
        }
        rows.push((format!("{species:?}"), id, values));
    }
    if regenerate {
        std::fs::write(PATH, serde_json::to_vec_pretty(&rows)?)?;
    }
    Ok(())
}

/// The game data lays many species down as another's carcass (a chicken as a
/// sheep, a hare as a deer), although the install draws each animal's own. It
/// is the installed graphic named like the animal's fall.
pub(super) fn own_carcass(
    graphics: &BTreeMap<i16, Graphic>,
    unit: i16,
    dying: i16,
    installed: impl Fn(&str) -> bool,
) -> Option<i16> {
    if !AnimalKind::ALL
        .iter()
        .any(|k| i32::from(k.rules().native_id) == i32::from(unit))
    {
        return None;
    }
    let fall = &graphics.get(&dying)?.parts.first()?.animation.file;
    let body = fall.replacen("_death", "_decay", 1);
    if body == *fall || !installed(&body) {
        return None;
    }
    graphics
        .iter()
        .find(|(_, g)| matches!(&g.parts[..], [only] if only.animation.file == body))
        .map(|(&id, _)| id)
}

/// The regional animal poses, as the actor pack's manifest keeps them.
pub(in crate::de) fn clips(selected: &[super::Selected]) -> Vec<AnimalClip> {
    selected
        .iter()
        .filter(|s| s.pose >= NAMED_SLOTS)
        .map(|s| AnimalClip {
            pose: s.pose as u16,
            unit: s.unit,
            sprite: s.sprite,
            cells: s.cells,
            frames: s.frames,
            angles: s.angles,
            seconds: s.seconds,
            replay: s.replay,
            terminal: s.terminal,
        })
        .collect()
}

#[cfg(test)]
mod tests;

/// Shared clips (for example one carcass used by several species) get their
/// own group. All other animations of an animal can share its chunks.
pub(in crate::de) fn groups(selected: &[super::Selected]) -> std::collections::BTreeMap<u32, u32> {
    use std::collections::{BTreeMap, BTreeSet};
    let animals: BTreeSet<_> = AnimalKind::ALL
        .iter()
        .map(|k| k.rules().native_id as i16)
        .collect();
    let mut users = BTreeMap::<u32, BTreeSet<i16>>::new();
    for clip in selected.iter().filter(|s| animals.contains(&s.unit)) {
        users.entry(clip.sprite).or_default().insert(clip.unit);
    }
    let mut groups = BTreeMap::new();
    users
        .into_iter()
        .map(|(sprite, species)| {
            let next = groups.len() as u32 + 1;
            (sprite, *groups.entry(species).or_insert(next))
        })
        .collect()
}
