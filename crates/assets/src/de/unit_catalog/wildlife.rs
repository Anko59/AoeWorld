//! Species identity and human-readable names are authored. All game values
//! come from that object's Gaia record in the same DAT as the native poses.
use crate::{Error, dat::de_civ, invalid};
use aoe_core::AnimalKind;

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

pub(super) fn write_sources(selected: &[super::Selected], named: usize) -> Result<(), Error> {
    let rows: Vec<_> = selected
        .iter()
        .filter(|s| s.pose >= named)
        .map(|s| {
            (
                s.pose, s.unit, s.sprite, s.cells, s.frames, s.angles, s.seconds, s.replay,
                s.terminal,
            )
        })
        .collect();
    std::fs::write(
        "local-assets/wildlife-poses.json",
        serde_json::to_vec(&rows)?,
    )?;
    Ok(())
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
