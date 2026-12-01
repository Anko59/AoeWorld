//! Compile the installed tech trees and selected DAT rows into the local game pack.
use super::*;
use aoe_assets::dat::{Cost, de_civ::Location};
use aoe_server::civilisations::{
    Civilisation, CivilisationPack, CivilisationTreeNode, NativeCombat, NativeEffectCommand,
    NativeLocation, NativeObject, NativeResearch, TreeKind,
};
use aoe_simulation::Stockpile;

const PACK: &str = "civilisations.json";
const EMBLEMS: &str = "civilisation-emblems";

pub(super) fn import(
    install: &Path,
    dat: &Dat<impl AsRef<[u8]>>,
    roster: &Roster,
    trees: &BTreeMap<String, Tree>,
    labels: &BTreeMap<i32, &str>,
    dat_blake3: String,
) -> Result<(), Failure> {
    let local = local_directory(&std::env::current_dir()?.join("local-assets"))?;
    let emblems = local_directory(&local.join(EMBLEMS))?;
    let civilisations = matched_civs(dat, roster, trees)?
        .filter(|&(_, _, tree)| tree.is_some())
        .map(|(id, info, tree)| {
            let tree = tree_view(tree.ok_or("missing playable tree")?, labels)?;
            let emblem = import_emblem(install, &emblems, info)?;
            let name = labels
                .get(&info.name_string_id)
                .ok_or_else(|| {
                    format!(
                        "missing civilisation name string for {}",
                        info.internal_name
                    )
                })?
                .to_string();
            let description = info
                .tech_tree_description_string_id
                .and_then(|id| labels.get(&id))
                .ok_or_else(|| format!("missing bonus description for {name}"))?;
            let (passive, team, age_resources) = passive_commands(dat, id);
            Ok(Civilisation {
                id: id.try_into()?,
                emblem,
                name,
                era: info.era.clone(),
                description: bonus_text(description),
                starting_scout_id: starting_scout(dat, id),
                objects: objects(dat, id, &tree)?,
                research: research(dat, &tree)?,
                passive,
                team,
                age_resources,
                tree,
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    if civilisations.is_empty() {
        return Err("the installation contains no playable civilisations".into());
    }
    let pack = CivilisationPack {
        dat_blake3,
        civilisations,
    };
    pack.validate_playable_rules()?;
    write_json(&local.join(PACK), &pack, false)?;
    println!(
        "Imported {} civilisations to {}",
        pack.civilisations.len(),
        local.join(PACK).display(),
    );
    Ok(())
}

fn passive_commands(
    dat: &Dat<impl AsRef<[u8]>>,
    id: usize,
) -> (
    Vec<NativeEffectCommand>,
    Vec<NativeEffectCommand>,
    [[i32; 4]; 3],
) {
    let civ = &dat.civs[id];
    let tree = effect(dat, civ.tree_effect);
    let team = effect(dat, civ.team_effect);
    let tree_grants = auto_grants(&dat.techs, tree);
    let mut passive: Vec<_> = tree
        .into_iter()
        .flat_map(|effect| effect.commands.iter().copied())
        .collect();
    let mut age_resources = [[0_i32; 4]; 3];
    for (index, tech) in dat.techs.iter().enumerate() {
        if !(tree_grants.contains(&index) || (tech.civ == id as i16 && hidden(tech))) {
            continue;
        }
        let Some(effect) = effect(dat, tech.effect) else {
            continue;
        };
        match passive_age(tech) {
            Some(0) => passive.extend(effect.commands.iter().copied()),
            Some(age) => {
                for &command in &effect.commands {
                    let (1, resource, 1, _, amount) = command else {
                        continue;
                    };
                    let slot = match resource {
                        0 => 0,
                        1 => 1,
                        2 => 3,
                        3 => 2,
                        _ => continue,
                    };
                    let stock = &mut age_resources[age - 1][slot];
                    *stock = stock.saturating_add(amount.round() as i32);
                }
            }
            None => {}
        }
    }
    let teams = team
        .into_iter()
        .flat_map(|effect| effect.commands.iter().copied());
    (passive, teams.collect(), age_resources)
}

fn passive_age(tech: &Tech) -> Option<usize> {
    let prerequisites: BTreeSet<_> = tech
        .requires
        .iter()
        .copied()
        .filter(|&id| id >= 0)
        .collect();
    match (
        tech.required_count,
        prerequisites.into_iter().collect::<Vec<_>>().as_slice(),
    ) {
        (0, _) | (1, [104]) | (2, [307, 639]) => Some(0),
        (1, [101]) => Some(1),
        (1, [102]) => Some(2),
        (1, [103]) => Some(3),
        _ => None,
    }
}

fn starting_scout(dat: &Dat<impl AsRef<[u8]>>, civ: usize) -> Option<u16> {
    const STARTING_SCOUT_RESOURCE: usize = 263;
    let id = *dat.civs.get(civ)?.resources.get(STARTING_SCOUT_RESOURCE)?;
    (id.fract() == 0.0 && (1.0..=f32::from(u16::MAX)).contains(&id)).then_some(id as u16)
}

pub(super) fn art(install: &Path, base: &Path) -> Result<(), Failure> {
    use aoe_assets::de::civilisations::{self, Object};
    let local = local_directory(&std::env::current_dir()?.join("local-assets"))?;
    let pack: CivilisationPack = serde_json::from_slice(&read(&local.join(PACK), 16)?)?;
    let compressed = read(&install.join(DAT_PATH), 64)?;
    let actual = blake3::hash(&compressed);
    if actual.to_hex().as_str() != pack.dat_blake3 {
        return Err(
            "the skirmish pack and art use different DAT builds; rerun assets-de-civilisations"
                .into(),
        );
    }
    let dat = decode(&compressed)?;
    drop(compressed);
    let objects: Vec<_> = pack
        .native_art_objects()
        .map(|(civ, id, building)| Object { civ, id, building })
        .collect();
    let playable: Vec<_> = pack.civilisations.iter().map(|civ| civ.id).collect();
    let report = civilisations::import(
        install,
        &local.join("packs"),
        &dat,
        &pack.dat_blake3,
        &objects,
        &playable,
    )?;
    crate::assets::overlay::attach_civilisations(base, &report.pack)?;
    println!(
        "Imported {} roster objects and building art for {} civilisations ({} animations, {} streamed cells, {} bytes) to {}",
        objects.len(),
        playable.len(),
        report.animations,
        report.frames,
        report.bytes,
        report.pack.display()
    );
    Ok(())
}

pub(super) fn tree_view(
    tree: &Tree,
    labels: &BTreeMap<i32, &str>,
) -> Result<Vec<CivilisationTreeNode>, Failure> {
    tree.civ_techs_buildings
        .iter()
        .chain(&tree.civ_techs_units)
        .map(|node| {
            let kind = match node.use_type.as_str() {
                "Unit" => TreeKind::Unit,
                "Building" => TreeKind::Building,
                "Tech" => TreeKind::Tech,
                other => return Err(format!("unknown tree node kind {other}").into()),
            };
            let available = match node.status.as_str() {
                "NotAvailable" => false,
                "ResearchRequired" | "ResearchedCompleted" => true,
                other => return Err(format!("unknown tree node status {other}").into()),
            };
            let name = node
                .name_string_id
                .and_then(|id| labels.get(&id).copied())
                .or(node.name.as_deref())
                .ok_or("tree node has no name")?;
            let name = name
                .replace("\\n", " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            Ok(CivilisationTreeNode {
                id: node.id.try_into()?,
                name,
                kind,
                available,
                age: node.age.and_then(|n| n.try_into().ok()),
                building: reference(node.building),
                link: reference(node.link),
                link_kind: node.link_kind.clone(),
                trigger_tech: reference(node.trigger_tech),
                node_type: node.kind.clone(),
            })
        })
        .collect()
}

fn reference(value: Option<i16>) -> Option<u16> {
    value.and_then(|id| id.try_into().ok())
}

fn objects(
    dat: &Dat<impl AsRef<[u8]>>,
    civ: usize,
    tree: &[CivilisationTreeNode],
) -> Result<BTreeMap<u16, NativeObject>, Failure> {
    let ids: BTreeSet<_> = tree
        .iter()
        .filter(|node| node.kind != TreeKind::Tech)
        .map(|node| node.id)
        .collect();
    let mut rows = BTreeMap::new();
    for id in ids {
        if let Some(unit) = dat.unit(civ, usize::from(id))? {
            rows.insert(id, object(dat, civ, unit)?);
        } else if tree
            .iter()
            .any(|n| n.id == id && n.kind != TreeKind::Tech && n.available)
        {
            return Err(format!("civilisation {civ} has no DAT object {id}").into());
        }
    }
    // The tree has one Trebuchet card. The live engine also has an unpacked actor.
    if rows.contains_key(&331)
        && let Some(unpacked) = dat.unit(civ, 42)?
    {
        rows.insert(42, object(dat, civ, unpacked)?);
    }
    Ok(rows)
}

fn object(dat: &Dat<impl AsRef<[u8]>>, civ: usize, unit: Unit) -> Result<NativeObject, Failure> {
    let (cost, locations) = unit.creatable.map_or_else(
        || Ok((Stockpile::default(), Vec::new())),
        |row| {
            Ok::<_, Failure>((
                stockpile(row.costs)?,
                row.locations.into_iter().map(location).collect(),
            ))
        },
    )?;
    Ok(NativeObject {
        unit_class: unit.class,
        hp: unit.hp,
        los_hundredths: hundredths(unit.los)?,
        footprint_hundredths: [
            hundredths(unit.footprint[0])?,
            hundredths(unit.footprint[1])?,
        ],
        garrison: unit.garrison,
        housing: unit
            .resource_storage
            .iter()
            .find_map(|&(id, amount, _)| (id == 4).then_some(amount.abs().round() as u16))
            .unwrap_or(0),
        enabled: unit.enabled != 0 && unit.disabled == 0,
        death_millis: animation_millis(dat, unit.dying, None),
        speed_hundredths: unit.speed.map(hundredths).transpose()?,
        cost,
        locations,
        required_tech: reference(unit.building.map(|b| b.required_tech)),
        combat: unit
            .combat
            .map(|row| {
                Ok::<_, Failure>(NativeCombat {
                    base_armour: row.base_armour,
                    attacks: row.attacks,
                    armours: row.armours,
                    reload_centiseconds: hundredths(row.reload)?,
                    range_hundredths: hundredths(row.range)?,
                    min_range_hundredths: hundredths(row.min_range)?,
                    projectile: projectile(dat, civ, row.projectile)?,
                    windup_millis: animation_millis(
                        dat,
                        row.attack_graphics[0],
                        Some(row.release_frame),
                    ),
                })
            })
            .transpose()?,
    })
}

fn projectile(
    dat: &Dat<impl AsRef<[u8]>>,
    civ: usize,
    reference: i16,
) -> Result<Option<aoe_simulation::civilisation::ImportedProjectile>, Failure> {
    let Ok(slot) = u16::try_from(reference) else {
        return Ok(None);
    };
    if slot == 0 {
        return Ok(None);
    }
    let Some(unit) = dat.unit(civ, usize::from(slot))? else {
        return Ok(None);
    };
    let Some(speed) = unit.speed else {
        return Ok(None);
    };
    let speed_hundredths = u16::try_from(hundredths(speed)?)?;
    Ok(
        (speed_hundredths > 0).then_some(aoe_simulation::civilisation::ImportedProjectile {
            id: slot,
            speed_hundredths,
        }),
    )
}

fn animation_millis(dat: &Dat<impl AsRef<[u8]>>, graphic: i16, frame: Option<i16>) -> Option<u16> {
    let source = dat.graphics.get(usize::try_from(graphic).ok()?)?.as_ref()?;
    let milliseconds = (frame.map_or(f64::from(source.frames), |frame| f64::from(frame.max(0)))
        * f64::from(source.seconds_per_frame)
        * 1000.0)
        .round();
    (0.0..=f64::from(u16::MAX))
        .contains(&milliseconds)
        .then_some(milliseconds as u16)
}

fn research(
    dat: &Dat<impl AsRef<[u8]>>,
    tree: &[CivilisationTreeNode],
) -> Result<BTreeMap<u16, NativeResearch>, Failure> {
    let mut pending: Vec<_> = tree
        .iter()
        .flat_map(|n| [(n.kind == TreeKind::Tech).then_some(n.id), n.trigger_tech])
        .flatten()
        .collect();
    let mut rows = BTreeMap::new();
    while let Some(id) = pending.pop() {
        if rows.contains_key(&id) {
            continue;
        }
        let row = dat
            .techs
            .get(usize::from(id))
            .ok_or_else(|| format!("missing DAT technology {id}"))?;
        let prerequisites: Vec<_> = row
            .requires
            .iter()
            .filter_map(|&id| reference(Some(id)))
            .collect();
        pending.extend(&prerequisites);
        let commands = usize::try_from(row.effect)
            .ok()
            .and_then(|id| dat.effects.get(id))
            .map_or(&[][..], |effect| effect.commands.as_slice());
        rows.insert(
            id,
            NativeResearch {
                cost: stockpile(row.cost)?,
                locations: row
                    .locations
                    .iter()
                    .map(|l| NativeLocation {
                        building: l.building,
                        seconds: l.time,
                        button: l.button,
                    })
                    .collect(),
                prerequisites,
                required_count: row.required_count,
                unit_attributes: commands
                    .iter()
                    .copied()
                    .filter(|&(op, _, _, attribute, _)| {
                        matches!(op, 0 | 4 | 5)
                            && matches!(attribute, 0 | 1 | 5 | 8 | 9 | 10 | 12 | 23)
                    })
                    .collect(),
                upgrades: commands
                    .iter()
                    .filter_map(|&(op, a, b, _, _)| {
                        (op == 3)
                            .then(|| Some((u16::try_from(a).ok()?, u16::try_from(b).ok()?)))
                            .flatten()
                    })
                    .collect(),
                enables: commands
                    .iter()
                    .filter_map(|&(op, a, b, _, _)| {
                        (op == 2 && b == 1).then(|| u16::try_from(a).ok()).flatten()
                    })
                    .collect(),
            },
        );
    }
    Ok(rows)
}

fn location(row: Location) -> NativeLocation {
    NativeLocation {
        building: row.building,
        seconds: row.time,
        button: row.button,
    }
}

pub(super) fn hundredths(value: f32) -> Result<i32, Failure> {
    let scaled = (f64::from(value) * 100.0).round();
    if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&scaled) {
        return Err("native statistic is outside the integer range".into());
    }
    Ok(scaled as i32)
}

pub(super) fn stockpile(costs: [Cost; 3]) -> Result<Stockpile, Failure> {
    let mut result = Stockpile::default();
    for row in costs.into_iter().filter(|r| r.enabled != 0) {
        let total = match row.resource {
            0 => &mut result.food,
            1 => &mut result.wood,
            2 => &mut result.stone,
            3 => &mut result.gold,
            _ => continue,
        };
        *total += u32::try_from(row.amount)?;
    }
    Ok(result)
}

pub(super) fn bonus_text(value: &str) -> String {
    value
        .replace("\\n", "\n")
        .replace("\\\"", "\"")
        .replace("<b>", "")
        .replace("</b>", "")
        .replace("<i>", "")
        .replace("</i>", "")
        .replace("&amp;", "&")
}

pub(super) fn emblem_name(value: &str) -> Result<&str, Failure> {
    let name = value
        .strip_prefix("/resources/civ_emblems/")
        .and_then(|s| s.strip_suffix(".png").map(|stem| (s, stem)))
        .filter(|(_, stem)| {
            !stem.is_empty()
                && stem.len() <= 64
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        })
        .ok_or("invalid civilisation emblem path")?;
    Ok(name.0)
}

fn import_emblem(install: &Path, emblems: &Path, info: &CivInfo) -> Result<String, Failure> {
    let filename = emblem_name(
        info.emblem_image_path
            .as_deref()
            .ok_or("missing emblem path")?,
    )?;
    let source = install
        .join("resources/_common/wpfg/resources/civ_emblems")
        .join(filename);
    let bytes = read(&source, 1)?;
    let mut decoder = png::Decoder::new(bytes.as_slice());
    let header = decoder.read_header_info()?;
    if header.width > 1024 || header.height > 1024 {
        return Err(format!("emblem exceeds dimension limit: {filename}").into());
    }
    let digest = blake3::hash(&bytes).to_hex();
    let name = format!("{digest}.png");
    let mut file = tempfile::NamedTempFile::new_in(emblems)?;
    file.write_all(&bytes)?;
    file.persist(emblems.join(&name))?;
    Ok(name)
}
