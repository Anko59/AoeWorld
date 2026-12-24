//! Turn requested native roles into a separate, streamed local sprite category.
use super::GRAPHICS;
use crate::{
    Error,
    catalog::civilisations::{BuildingArt, CivilisationArt, DamageArt, ProjectileArt, UnitArt},
    dat::de_civ::{Dat, Unit},
    invalid,
    pack::{
        self,
        atlas::{SpriteRef, write_pack_streamed},
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

mod architecture;
mod sources;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Object {
    pub civ: u16,
    pub id: u16,
    pub building: bool,
}

pub struct ArtReport {
    pub pack: PathBuf,
    pub animations: usize,
    pub frames: usize,
    pub bytes: u64,
}

/// DAT units drawn for managers (`aoe_core::manager_art`, pinned by `real_all_unit_manager_art_*`).
const MANAGER_ART_UNITS: [i16; 63] = [
    434, 125, 1572, 1186, // king, monk, merchant, envoy
    // Heroes, as General, Captain and Vassal.
    632, 1669, 629, 1675, 1677, 1727, 223, 1715, 1713, 1725, 2724, 2721, 1265, 1822, 2398, 943,
    1275, 777, 1267, 437, 1764, 1180, 1954, 2034, 2042, 1035, 1074, 2637, 1671, 1673, 1679, 1718,
    2722, 1266, 1821, 2403, 1815, 698, 1766, 1165, 2040, 2038, 1080, 2640, 1687, 1681, 1721, 2723,
    193, 932, 2401, 1036, 702, 1268, 1769, 1160, 1978, 1066, 2643,
];

pub fn import(
    install: &Path,
    output_root: &Path,
    dat: &Dat<impl AsRef<[u8]>>,
    dat_blake3: &str,
    objects: &[Object],
    playable: &[u16],
) -> Result<ArtReport, Error> {
    let output_root = pack::output_path(output_root)?;
    let install = install.canonicalize()?;
    if install.starts_with(&output_root) || output_root.starts_with(&install) {
        return Err(invalid(
            "DE civilisation art",
            0,
            "install and output paths overlap",
        ));
    }
    let mut catalogue = CivilisationArt {
        dat_blake3: dat_blake3.to_owned(),
        ..Default::default()
    };
    let mut needed = BTreeMap::new();
    let mut projectiles = BTreeMap::new();
    let mut icon_units = BTreeMap::new();
    let mut assemblies = architecture::Assemblies::new(&dat.graphics);
    let architecture = playable.iter().flat_map(|&civ| {
        crate::catalog::GAMEPLAY_BUILDING_IDS
            .iter()
            .filter(|&&id| !matches!(id, 50 | 199)) // Farm ground and Fish Trap water layers.
            .map(move |&id| Object {
                civ,
                id: id as u16,
                building: true,
            })
    });
    let requests: BTreeSet<_> = objects.iter().copied().chain(architecture).collect();
    for object in requests {
        let stock_building = object.building
            && crate::catalog::GAMEPLAY_BUILDING_IDS.contains(&i32::from(object.id));
        let unit = match dat.unit(usize::from(object.civ), usize::from(object.id))? {
            Some(unit) if !stock_building || unit.building.is_some() => unit,
            _ if stock_building => continue,
            _ => {
                return Err(invalid(
                    "DE civilisation art",
                    0,
                    format!("missing object {} for civ {}", object.id, object.civ),
                ));
            }
        };
        if object.building {
            let entry = assemblies.building(dat, object, &unit)?;
            let (standing, lifecycle, rubble) = if stock_building {
                (4, 8, 1)
            } else {
                (24, 32, 8)
            };
            record_graphics(
                &mut needed,
                [
                    (entry.idle, standing),
                    (entry.open, standing),
                    (entry.construction, lifecycle),
                    (entry.death, lifecycle),
                    (entry.rubble, rubble),
                    (entry.garrison, FLAG_SAMPLES),
                ]
                .into_iter()
                .chain(
                    entry
                        .damaged
                        .iter()
                        .map(|stage| (Some(stage.graphic), standing)),
                ),
            );
            catalogue.buildings.push(entry);
        } else {
            let entry = unit_art(dat, object, &unit)?;
            // A manager unit (king, monk, merchant, hero) has one icon per region: only its art is used.
            if unit.icon >= 0
                && !MANAGER_ART_UNITS.contains(&unit.id)
                && icon_units
                    .insert(unit.id, unit.icon)
                    .is_some_and(|old| old != unit.icon)
            {
                return Err(invalid(
                    "DE civilisation art",
                    0,
                    format!("conflicting icon indices for unit {}", unit.id),
                ));
            }
            // Bound the roster's cells while keeping its native pose lengths.
            record_graphics(
                &mut needed,
                [
                    (entry.idle, 16),
                    (entry.moving, 16),
                    (entry.working, 16),
                    (entry.attack, 24),
                    (entry.death, 12),
                    (entry.decay, 8),
                ],
            );
            catalogue.units.push(entry);
        }
        let hits = [
            unit.combat.as_ref().and_then(|r| reference(r.projectile)),
            unit.creatable
                .as_ref()
                .and_then(|r| u16::try_from(r.secondary_projectile).ok()),
            unit.creatable
                .as_ref()
                .and_then(|r| u16::try_from(r.charge_projectile).ok()),
        ];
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
                record_graphics(&mut needed, [(Some(art), 16)]);
                projectiles.insert(
                    id,
                    ProjectileArt {
                        id,
                        art,
                        arc: shot.projectile_arc.unwrap_or(0.0),
                    },
                );
            }
        }
    }
    catalogue.projectiles = projectiles.into_values().collect();

    let graphics = install.join(GRAPHICS);
    let mut source = sources::SourceCatalog::new(dat, &install, &graphics);
    let mut selected = Vec::new();
    let mut sprites = Vec::new();
    let mut hasher = blake3::Hasher::new();
    hasher
        .update(b"local streamed civilisation art and architecture, SLD deltas and source-over\0");
    hasher.update(dat_blake3.as_bytes());
    for (id, samples) in needed {
        if let Some(resolved) = source.resolve(id, samples, assemblies.roots(id))? {
            let hash = resolved.hash(&install)?;
            hasher.update(hash.as_bytes());
            sprites.push(SpriteRef {
                id: resolved.animation.source(),
                hash,
                frames: resolved.animation.frame_count() as usize,
            });
            catalogue.animations.push(resolved.animation);
            selected.push(resolved);
        }
    }
    let slot = |id| {
        catalogue
            .animations
            .binary_search_by_key(&id, |a| a.id)
            .ok()
            .and_then(|index| u16::try_from(index).ok())
    };
    let available = |art: Option<u16>| art.and_then(slot);
    for row in &mut catalogue.units {
        (
            row.idle,
            row.moving,
            row.working,
            row.attack,
            row.death,
            row.decay,
        ) = (
            available(row.idle),
            available(row.moving),
            available(row.working),
            available(row.attack),
            available(row.death),
            available(row.decay),
        );
    }
    for row in &mut catalogue.buildings {
        (
            row.idle,
            row.open,
            row.construction,
            row.death,
            row.rubble,
            row.garrison,
        ) = (
            available(row.idle),
            available(row.open),
            available(row.construction),
            available(row.death),
            available(row.rubble),
            available(row.garrison),
        );
        row.damaged.retain_mut(|stage| {
            let Some(index) = slot(stage.graphic) else {
                return false;
            };
            stage.graphic = index;
            true
        });
    }
    catalogue.projectiles.retain_mut(|row| {
        let Some(index) = slot(row.art) else {
            return false;
        };
        row.art = index;
        true
    });
    if !catalogue.valid() {
        return Err(invalid(
            "DE civilisation art",
            0,
            "invalid animation catalogue",
        ));
    }
    let catalogue_bytes = catalogue.encode();
    if catalogue_bytes.len() > crate::catalog::civilisations::MAX_CATALOGUE_BYTES {
        return Err(invalid(
            "DE civilisation art",
            0,
            "catalogue exceeds its byte limit",
        ));
    }
    println!(
        "Resolved {} civilisation animations and {} cells before compression",
        sprites.len(),
        sprites.iter().map(|s| s.frames).sum::<usize>()
    );
    hasher.update(&catalogue_bytes);
    let icons = super::icons::resolve_imported(&install, icon_units, &mut hasher)?;
    let streamed = sprites.len();
    sprites.extend(icons.refs());
    let mut decoded = None::<(usize, sources::Decoder)>;
    let pack = write_pack_streamed(
        &output_root,
        hasher.finalize().to_hex().to_string(),
        &sprites,
        Vec::new(),
        Vec::new(),
        |index, _| index < streamed,
        |index, frame| {
            if index >= streamed {
                return icons.frame(index - streamed);
            }
            let source = &selected[index];
            let decoder = decoder(&mut decoded, index, &install, source)?;
            source.frame(decoder, frame)
        },
    )?;
    icons.write(&pack)?;
    // The content-addressed directory is immutable once linked to a base pack.
    let path = pack.join(crate::catalog::civilisations::CATALOGUE_FILE);
    if !path.exists() {
        let draft = pack.join(format!(".catalogue-{}.tmp", std::process::id()));
        fs::write(&draft, catalogue_bytes)?;
        fs::rename(draft, path)?;
    }
    let bytes = fs::read_dir(&pack)?.try_fold(0_u64, |sum, entry| {
        Ok::<_, std::io::Error>(sum.saturating_add(entry?.metadata()?.len()))
    })?;
    Ok(ArtReport {
        pack,
        animations: streamed,
        frames: sprites[..streamed].iter().map(|s| s.frames).sum(),
        bytes,
    })
}

/// A flag waves for three seconds (90 native cells); thirty evenly spaced
/// cells keep that cycle at ten frames per second.
const FLAG_SAMPLES: u16 = 30;

fn record_graphics(
    selected: &mut BTreeMap<u16, u16>,
    roles: impl IntoIterator<Item = (Option<u16>, u16)>,
) {
    for (id, samples) in roles {
        if let Some(id) = id {
            let limit = selected.entry(id).or_default();
            *limit = (*limit).max(samples);
        }
    }
}

fn decoder<'a>(
    cache: &'a mut Option<(usize, sources::Decoder)>,
    index: usize,
    install: &Path,
    source: &sources::Source,
) -> Result<&'a mut sources::Decoder, Error> {
    if cache.as_ref().is_none_or(|&(key, _)| key != index) {
        let next = source.decoder(install)?;
        *cache = Some((index, next));
    }
    cache
        .as_mut()
        .map(|(_, decoder)| decoder)
        .ok_or_else(|| invalid("DE civilisation art", 0, "missing sprite decoder"))
}

fn reference(id: i16) -> Option<u16> {
    u16::try_from(id).ok()
}

fn unit_art(dat: &Dat<impl AsRef<[u8]>>, object: Object, unit: &Unit) -> Result<UnitArt, Error> {
    let corpse = reference(unit.dead_unit)
        .map(|id| dat.unit(usize::from(object.civ), usize::from(id)))
        .transpose()?
        .flatten();
    Ok(UnitArt {
        civ: object.civ,
        id: object.id,
        idle: reference(unit.standing[0]),
        moving: unit.walking.and_then(|graphic| reference(graphic[0])),
        working: unit
            .tasks
            .iter()
            .chain(&unit.shared_tasks)
            .find_map(|task| reference(task.graphics[2])),
        attack: unit
            .combat
            .as_ref()
            .and_then(|c| reference(c.attack_graphics[0])),
        death: reference(unit.dying),
        decay: corpse
            .and_then(|u| reference(u.standing[0]))
            .or_else(|| reference(unit.undead)),
    })
}
