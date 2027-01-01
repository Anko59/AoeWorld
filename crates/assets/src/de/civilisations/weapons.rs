//! Resolve weapon offsets and flight art without altering simulation stats.
use super::{CivilisationArt, Dat, Error, Object, invalid, record_graphics, reference};
use crate::{
    catalog::{
        civilisations::{Launcher, ProjectileArt},
        units::Pose,
    },
    de::unit_catalog::BINDINGS,
};
use std::collections::{BTreeMap, BTreeSet};

fn chemistry(dat: &Dat<impl AsRef<[u8]>>) -> BTreeMap<u16, u16> {
    dat.techs
        .iter()
        .find(|tech| tech.name == "Chemistry")
        .and_then(|tech| dat.effects.get(usize::try_from(tech.effect).ok()?))
        .into_iter()
        .flat_map(|effect| &effect.commands)
        .filter_map(|&(op, from, to, _, _)| match op {
            3 => Some((reference(from)?, reference(to)?)),
            _ => None,
        })
        .collect()
}

pub(super) fn collect(
    dat: &Dat<impl AsRef<[u8]>>,
    playable: &[u16],
    objects: &[Object],
    catalogue: &mut CivilisationArt,
    needed: &mut BTreeMap<u16, u16>,
) -> Result<BTreeMap<u16, Launcher>, Error> {
    let mut projectiles = BTreeMap::new();
    let mut launchers = BTreeMap::new();
    let upgrades = chemistry(dat);
    // Stock actors bypass the civilisation tree, but their weapons still
    // need the same private graphics and launch offsets.
    let stock = playable.first().into_iter().flat_map(|&civ| {
        BINDINGS.iter().filter_map(move |row| {
            Some(Object {
                civ,
                id: reference(row.unit)?,
                building: false,
            })
        })
    });
    let weapons: BTreeSet<_> = objects
        .iter()
        .copied()
        .chain(stock)
        .chain(catalogue.buildings.iter().map(|row| Object {
            civ: row.civ,
            id: row.id,
            building: true,
        }))
        .collect();
    for object in weapons {
        let Some(unit) = dat.unit(usize::from(object.civ), usize::from(object.id))? else {
            continue;
        };
        let hits = [
            unit.combat.as_ref().and_then(|r| reference(r.projectile)),
            unit.creatable
                .as_ref()
                .and_then(|r| u16::try_from(r.secondary_projectile).ok()),
            unit.creatable
                .as_ref()
                .and_then(|r| u16::try_from(r.charge_projectile).ok()),
        ];
        // A garrison-only weapon (Town Center) can have no primary.
        if let Some(combat) = &unit.combat
            && let Some(projectile) = launcher_projectile(hits)
        {
            launchers.entry(object.id).or_insert(Launcher {
                id: object.id,
                projectile,
                offset: combat.launch_offset,
            });
        }
        for id in hits.into_iter().flatten().filter(|&id| id != 0) {
            if projectiles.contains_key(&id) {
                continue;
            }
            let Some(shot) = dat.unit(usize::from(object.civ), usize::from(id))? else {
                return Err(invalid(
                    "DE civilisation art",
                    0,
                    format!("missing projectile {id}"),
                ));
            };
            if let Some(art) = reference(shot.standing[0]) {
                let chemistry = if let Some(&upgrade) = upgrades.get(&id) {
                    dat.unit(usize::from(object.civ), usize::from(upgrade))?
                        .and_then(|row| reference(row.standing[0]))
                } else {
                    None
                };
                record_graphics(needed, [(Some(art), 16), (chemistry, 16)]);
                projectiles.insert(
                    id,
                    ProjectileArt {
                        id,
                        art,
                        chemistry,
                        arc: shot.projectile_arc.unwrap_or(0.0),
                    },
                );
            }
        }
    }
    catalogue.projectiles = projectiles.into_values().collect();

    // Hunting is a task of the stock villager in the simulation. Its
    // ranged weapon belongs to a distinct work pose in the DAT.
    let binding = |pose| {
        BINDINGS
            .iter()
            .find(|row| row.pose == pose)
            .and_then(|row| reference(row.unit))
    };
    if let Some(id) = binding(Pose::VillagerAttack)
        && let Some(hunter) = binding(Pose::HunterAttack)
        && let Some(&weapon) = launchers.get(&hunter)
    {
        launchers.insert(id, Launcher { id, ..weapon });
    }
    Ok(launchers)
}

fn launcher_projectile([primary, secondary, _]: [Option<u16>; 3]) -> Option<u16> {
    primary
        .filter(|&id| id != 0)
        .or(secondary.filter(|&id| id != 0))
}

#[cfg(test)]
mod tests;
