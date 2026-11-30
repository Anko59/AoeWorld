//! The installed UI files distinguish available unique units from DAT slots
//! that are cloned into almost every civilisation, including Gaia.
use super::*;
use serde::Deserialize;
use std::ffi::OsStr;

#[derive(Deserialize)]
pub(super) struct Roster {
    pub civilization_list: Vec<CivInfo>,
}

#[derive(Deserialize)]
pub(super) struct CivInfo {
    pub internal_name: String,
    pub tech_tree_name: String,
    pub era: String,
    pub name_string_id: i32,
    pub emblem_image_path: Option<String>,
    pub tech_tree_description_string_id: Option<i32>,
    pub unique_unit_id: Option<usize>,
    pub elite_unique_unit_id: Option<usize>,
    pub unique_tech_id_1: Option<usize>,
    pub unique_tech_id_2: Option<usize>,
    pub unique_unit_upgrade_id: Option<usize>,
}

impl CivInfo {
    pub fn dat_name(&self) -> &str {
        match self.internal_name.as_str() {
            "Britons" => "British",
            "Franks" => "French",
            "Byzantines" => "Byzantine",
            "Mayans" => "Mayan",
            "Indians" => "Hindustanis",
            name => name,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Tree {
    civ_id: String,
    pub(super) civ_techs_buildings: Vec<Node>,
    pub(super) civ_techs_units: Vec<Node>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Node {
    #[serde(rename(deserialize = "Node ID"))]
    pub id: usize,
    #[serde(rename(deserialize = "Name"))]
    pub(super) name: Option<String>,
    #[serde(rename(deserialize = "Name String ID"))]
    pub(super) name_string_id: Option<i32>,
    #[serde(rename(deserialize = "Link Node Type"))]
    pub(super) link_kind: Option<String>,
    #[serde(rename(deserialize = "Node Type"))]
    pub(super) kind: Option<String>,
    #[serde(rename(deserialize = "Use Type"))]
    pub(super) use_type: String,
    #[serde(rename(deserialize = "Node Status"))]
    pub(super) status: String,
    #[serde(rename(deserialize = "Age ID"))]
    pub(super) age: Option<i16>,
    #[serde(rename(deserialize = "Building ID"))]
    pub(super) building: Option<i16>,
    #[serde(rename(deserialize = "Link ID"))]
    pub(super) link: Option<i16>,
    #[serde(rename(deserialize = "Trigger Tech ID"))]
    pub(super) trigger_tech: Option<i16>,
}

impl Tree {
    pub fn unique(&self, kind: &str) -> BTreeSet<usize> {
        self.civ_techs_buildings
            .iter()
            .chain(&self.civ_techs_units)
            .filter(|n| n.kind.as_deref() == Some(kind) && n.status != "NotAvailable")
            .map(|n| n.id)
            .collect()
    }
}

pub(super) fn trees(dir: &Path) -> Result<BTreeMap<String, Tree>, Failure> {
    let mut trees = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension() == Some(OsStr::new("json")) {
            let tree: Tree = read_json(&path)?;
            if trees.insert(tree.civ_id.clone(), tree).is_some() || trees.len() > 128 {
                return Err("duplicate or excessive local tech trees".into());
            }
        }
    }
    Ok(trees)
}

pub(super) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Failure> {
    let bytes = read(path, 2)?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(bytes).map_err(|e| format!("{}: {e}", path.display()).into())
}

pub(super) fn strings(raw: &str) -> BTreeMap<i32, &str> {
    raw.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let (id, text) = line.trim().split_once(char::is_whitespace)?;
            Some((
                id.parse().ok()?,
                text.trim().strip_prefix('"')?.strip_suffix('"')?,
            ))
        })
        .collect()
}
