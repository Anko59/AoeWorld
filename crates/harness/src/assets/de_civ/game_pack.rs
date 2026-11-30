//! Compile the installed tech trees and selected DAT rows into the local game pack.
use super::*;
use aoe_assets::dat::{Cost, de_civ::Location};
use aoe_server::civilisations::{
    Civilisation, CivilisationPack, CivilisationTreeNode, NativeCombat, NativeLocation,
    NativeObject, NativeResearch, TreeKind,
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
        .filter(|&(_, info, tree)| info.era == "base" && tree.is_some())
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
            Ok(Civilisation {
                id: id.try_into()?,
                emblem,
                name,
                era: info.era.clone(),
                description: bonus_text(description),
                objects: objects(dat, id, &tree)?,
                research: research(dat, &tree)?,
                tree,
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    if civilisations.is_empty() {
        return Err("the installation contains no playable base civilisations".into());
    }
    let pack = CivilisationPack {
        dat_blake3,
        civilisations,
    };
    write_json(&local.join(PACK), &pack, false)?;
    println!(
        "Imported {} base civilisations to {}",
        pack.civilisations.len(),
        local.join(PACK).display(),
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
            rows.insert(id, object(unit)?);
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
        rows.insert(42, object(unpacked)?);
    }
    Ok(rows)
}

fn object(unit: Unit) -> Result<NativeObject, Failure> {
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
        hp: unit.hp,
        los_hundredths: hundredths(unit.los)?,
        footprint_hundredths: [
            hundredths(unit.footprint[0])?,
            hundredths(unit.footprint[1])?,
        ],
        garrison: unit.garrison,
        speed_hundredths: unit.speed.map(hundredths).transpose()?,
        cost,
        locations,
        required_tech: reference(unit.building.map(|b| b.required_tech)),
        combat: unit
            .combat
            .map(|row| {
                Ok::<_, Failure>(NativeCombat {
                    attacks: row.attacks,
                    armours: row.armours,
                    reload_centiseconds: hundredths(row.reload)?,
                    range_hundredths: hundredths(row.range)?,
                    min_range_hundredths: hundredths(row.min_range)?,
                })
            })
            .transpose()?,
    })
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
