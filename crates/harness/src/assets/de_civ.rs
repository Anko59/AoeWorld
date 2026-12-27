//! Local-only roster and generic rule comparison from the licensed install.
mod comparison;
mod dropped;
mod game_pack;
mod metadata;
#[cfg(test)]
mod tests;

use aoe_assets::dat::de_civ::{DAT_PATH, Dat, Tech, Unit, decode};
use aoe_assets::dat::de_survey::Effect;
use metadata::{CivInfo, Roster, Tree, read_json, strings};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::Path,
};

type Failure = Box<dyn std::error::Error>;
type Counters = BTreeMap<u8, usize>;
const STRINGS_DIR: &str = "resources/en/strings/key-value";
const REPORT: &str = "de-civ-roster.json";

pub(super) fn art(install: &Path, base: &Path) -> Result<(), Failure> {
    game_pack::art(install, base)
}

pub(super) fn run(install: &Path, game_rules: bool) -> Result<(), Failure> {
    let install = install.canonicalize()?;
    let path = install.join(DAT_PATH);
    let compressed = read(&path, 64)?;
    let source_hash = blake3::hash(&compressed).to_hex().to_string();
    let dat = decode(&compressed)?;
    drop(compressed);
    let dir = path.parent().ok_or("missing install data directory")?;
    let roster: Roster = read_json(&dir.join("civilizations.json"))?;
    let trees = metadata::trees(&dir.join("CivTechTrees"))?;
    let strings_dir = install.join(STRINGS_DIR);
    let base = String::from_utf8(read(&strings_dir.join("key-value-strings-utf8.txt"), 32)?)?;
    let chronicles = strings_dir.join("key-value-paphos-strings-utf8.txt");
    let chronicles = match read(&chronicles, 32) {
        Ok(bytes) => String::from_utf8(bytes)?,
        Err(err)
            if err
                .downcast_ref::<std::io::Error>()
                .is_some_and(|err| err.kind() == std::io::ErrorKind::NotFound) =>
        {
            String::new()
        }
        Err(err) => return Err(err),
    };
    let mut labels = strings(&base);
    labels.extend(strings(&chronicles));
    if game_rules {
        return game_pack::import(&install, &dat, &roster, &trees, &labels, source_hash);
    }
    let (civs, counts) = roster_report(&dat, &roster, &trees, &labels)?;
    let franks = roster
        .civilization_list
        .iter()
        .position(|c| c.tech_tree_name == "FRANKS")
        .ok_or("Franks are missing from the installed roster")?;
    let diff = comparison::franks(&dat, franks)?;
    let path = write_report(
        &std::env::current_dir()?,
        &json!({
            "source_version": "VER 8.9",
            "source_dat_blake3": source_hash,
            "civilisations": civs,
            "effect_coverage": counts,
            "effects": dat.effects,
            "technologies": dat.techs,
            "graphics": dat.graphics,
            "dat_connection_ids": dat.connections,
            "franks_vs_generic": diff
        }),
    )?;
    println!(
        "DE roster proof: {} DAT civilisations, {} playable trees, {} unit records, {} technologies, {} effects, {} graphics",
        dat.civs.len(),
        trees.len(),
        dat.civs.iter().map(|c| c.unit_count()).sum::<usize>(),
        dat.techs.len(),
        dat.effects.len(),
        dat.graphics.iter().flatten().count(),
    );
    println!("Private comparison and roster: {}", path.display());
    Ok(())
}

fn read(path: &Path, max_mib: u64) -> Result<Vec<u8>, Failure> {
    let limit = max_mib * 1024 * 1024;
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(format!("{} exceeds {max_mib} MiB", path.display()).into());
    }
    Ok(bytes)
}

fn write_report(root: &Path, data: &Value) -> Result<std::path::PathBuf, Failure> {
    let local = local_directory(&root.join("local-assets"))?;
    let path = local.join(REPORT);
    write_json(&path, data, true)?;
    Ok(path)
}

fn local_directory(path: &Path) -> Result<std::path::PathBuf, Failure> {
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err.into()),
    }
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(format!("{} must be a real directory", path.display()).into());
    }
    Ok(path.to_owned())
}

fn write_json(path: &Path, data: &impl Serialize, pretty: bool) -> Result<(), Failure> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("missing output directory")?)?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        if pretty {
            serde_json::to_writer_pretty(&mut writer, data)?;
        } else {
            serde_json::to_writer(&mut writer, data)?;
        }
        writer.write_all(b"\n")?;
        writer.flush()?;
    }
    file.persist(path)?;
    Ok(())
}

#[derive(Default, Serialize)]
struct Coverage {
    civ_bonus_effects: Counters,
    team_bonus_effects: Counters,
    tree_effects: Counters,
    unique_tech_effects: Counters,
}

fn roster_report(
    dat: &Dat<impl AsRef<[u8]>>,
    roster: &Roster,
    trees: &BTreeMap<String, Tree>,
    labels: &BTreeMap<i32, &str>,
) -> Result<(Vec<Value>, Coverage), Failure> {
    let mut counts = Coverage::default();
    let rows = matched_civs(dat, roster, trees)?
        .map(|(id, info, tree)| civ_report(dat, id, info, tree, labels, &mut counts))
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok((rows, counts))
}

fn matched_civs<'a>(
    dat: &Dat<impl AsRef<[u8]>>,
    roster: &'a Roster,
    trees: &'a BTreeMap<String, Tree>,
) -> Result<impl Iterator<Item = (usize, &'a CivInfo, Option<&'a Tree>)>, Failure> {
    if roster.civilization_list.len() != dat.civs.len() || trees.len() + 1 != dat.civs.len() {
        return Err("DAT, civilisation metadata and playable tech-tree counts disagree".into());
    }
    let rows = roster
        .civilization_list
        .iter()
        .zip(&dat.civs)
        .enumerate()
        .map(|(id, (info, civ))| {
            if !info.dat_name().eq_ignore_ascii_case(&civ.name) {
                return Err(format!("DAT and metadata disagree at civilisation {id}").into());
            }
            let tree = trees.get(&info.tech_tree_name);
            if (id == 0) != tree.is_none() {
                return Err(format!("unexpected tech-tree presence for civilisation {id}").into());
            }
            Ok((id, info, tree))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(rows.into_iter())
}

fn civ_report(
    dat: &Dat<impl AsRef<[u8]>>,
    id: usize,
    info: &CivInfo,
    tree: Option<&Tree>,
    labels: &BTreeMap<i32, &str>,
    counts: &mut Coverage,
) -> Result<Value, Failure> {
    let civ = &dat.civs[id];
    let tree_effect = effect(dat, civ.tree_effect);
    let team = effect(dat, civ.team_effect);
    let mut unique_units = tree.map_or_else(BTreeSet::new, |t| t.unique("UniqueUnit"));
    unique_units.extend(info.unique_unit_id);
    unique_units.extend(info.elite_unique_unit_id);
    let buildings = tree.map_or_else(BTreeSet::new, |t| t.unique("UniqueBuilding"));
    let mut unique_techs = tree.map_or_else(BTreeSet::new, |t| t.unique("UniqueTech"));
    unique_techs.extend(info.unique_tech_id_1);
    unique_techs.extend(info.unique_tech_id_2);
    let related_units = unique_units
        .into_iter()
        .map(|u| unit_report(dat, id, u, labels))
        .collect::<Result<Vec<_>, _>>()?;
    let related_buildings = buildings
        .into_iter()
        .map(|u| unit_report(dat, id, u, labels))
        .collect::<Result<Vec<_>, _>>()?;
    let related_techs = unique_techs
        .into_iter()
        .map(|t| tech_report(dat, t, labels))
        .collect::<Result<Vec<_>, _>>()?;
    let owned: Vec<_> = dat
        .techs
        .iter()
        .enumerate()
        .filter(|(_, t)| t.civ == id as i16)
        .collect();
    let bonus_techs: BTreeSet<_> = owned
        .iter()
        .filter(|(_, t)| hidden(t))
        .map(|(i, _)| *i)
        .collect();
    let tree_grants = auto_grants(&dat.techs, tree_effect);
    let team_grants = auto_grants(&dat.techs, team);
    let hidden_ids: BTreeSet<_> = bonus_techs
        .iter()
        .chain(&tree_grants)
        .chain(&team_grants)
        .copied()
        .collect();
    let bonus = hidden_ids
        .iter()
        .map(|&t| tech_report(dat, t, labels))
        .collect::<Result<Vec<_>, _>>()?;
    if id != 0 {
        tally(&mut counts.tree_effects, tree_effect);
        tally(&mut counts.team_bonus_effects, team);
        tally_techs(&mut counts.civ_bonus_effects, dat, hidden_ids);
        tally_techs(
            &mut counts.unique_tech_effects,
            dat,
            related_techs.iter().map(|t| t.id),
        );
    }
    Ok(json!({
        "id": id,
        "name": labels.get(&info.name_string_id).copied().unwrap_or(&info.internal_name),
        "era": info.era,
        "dat": civ,
        "defined_unit_slots": civ.unit_count(),
        "unit_slot_count": civ.unit_slots(),
        "unique_units": related_units,
        "unique_buildings": related_buildings,
        "unique_techs": related_techs,
        "elite_upgrade_tech_id": info.unique_unit_upgrade_id,
        "civ_tree_effect": tree_effect,
        "team_bonus": team,
        "hidden_owned_tech_ids": bonus_techs,
        "tree_auto_research_tech_ids": tree_grants,
        "team_auto_research_tech_ids": team_grants,
        "civ_bonus_techs": bonus,
        "all_civ_owned_tech_ids": owned.iter().map(|(id, _)| id).collect::<Vec<_>>(),
        "availability_tree": tree,
    }))
}

fn hidden(tech: &Tech) -> bool {
    tech.effect >= 0 && tech.locations.iter().all(|l| l.building <= 0)
}

fn auto_grants(techs: &[Tech], effect: Option<&Effect>) -> BTreeSet<usize> {
    // Subcommand 12 sets research state for the player (8) or team (18). A queueable
    // technology leaves it manual; forcing it or enabling hidden research is
    // a candidate for auto-completion.
    effect
        .into_iter()
        .flat_map(|e| &e.commands)
        .filter(|&&(kind, _, attribute, _, _)| matches!(kind, 8 | 18) && attribute == 12)
        .filter_map(|&(_, id, _, _, state)| {
            let id = usize::try_from(id).ok()?;
            let tech = techs.get(id)?;
            (state == 2.0 || (state == 1.0 && hidden(tech))).then_some(id)
        })
        .collect()
}

fn effect(dat: &Dat<impl AsRef<[u8]>>, id: i16) -> Option<&Effect> {
    dat.effects.get(id as usize)
}

#[derive(Serialize)]
struct TechReport<'a> {
    id: usize,
    label: Option<&'a str>,
    technology: &'a Tech,
    effect: Option<&'a Effect>,
}

fn tech_report<'a>(
    dat: &'a Dat<impl AsRef<[u8]>>,
    id: usize,
    labels: &BTreeMap<i32, &'a str>,
) -> Result<TechReport<'a>, Failure> {
    let tech = dat
        .techs
        .get(id)
        .ok_or_else(|| format!("missing technology {id}"))?;
    Ok(TechReport {
        id,
        label: labels.get(&tech.language_name).copied(),
        technology: tech,
        effect: effect(dat, tech.effect),
    })
}

fn unit_report(
    dat: &Dat<impl AsRef<[u8]>>,
    civ: usize,
    id: usize,
    labels: &BTreeMap<i32, &str>,
) -> Result<Value, Failure> {
    let unit = required_unit(dat, civ, id)?;
    let projectiles = comparison::projectiles(dat, civ, &unit)?;
    Ok(
        json!({"label": labels.get(&unit.language_name), "record": unit, "projectiles": projectiles}),
    )
}

fn required_unit(dat: &Dat<impl AsRef<[u8]>>, civ: usize, id: usize) -> Result<Unit, Failure> {
    dat.unit(civ, id)?
        .ok_or_else(|| format!("missing civilisation {civ} unit {id}").into())
}

fn tally_techs(
    counts: &mut Counters,
    dat: &Dat<impl AsRef<[u8]>>,
    ids: impl IntoIterator<Item = usize>,
) {
    let effects: BTreeSet<_> = ids.into_iter().map(|id| dat.techs[id].effect).collect();
    tally(counts, effects.into_iter().filter_map(|id| effect(dat, id)));
}

fn tally<'a>(counts: &mut Counters, effects: impl IntoIterator<Item = &'a Effect>) {
    for effect in effects {
        let commands: BTreeSet<_> = effect.commands.iter().map(|c| c.0).collect();
        for command in commands {
            *counts.entry(command).or_default() += 1;
        }
    }
}
