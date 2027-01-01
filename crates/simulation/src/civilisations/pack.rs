use crate::{
    Stockpile,
    civilisation::{ImportedProjectile, NativeBlast},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type NativeEffectCommand = (u8, i16, i16, i16, f32);

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CivilisationPack {
    pub dat_blake3: String,
    pub civilisations: Vec<Civilisation>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Civilisation {
    pub id: u16,
    pub name: String,
    pub era: String,
    pub emblem: String,
    pub description: String,
    pub starting_scout_id: Option<u16>,
    pub tree: Vec<CivilisationTreeNode>,
    pub objects: BTreeMap<u16, NativeObject>,
    pub research: BTreeMap<u16, NativeResearch>,
    /// Ordered commands for passive effects that start with the match.
    pub passive: Vec<NativeEffectCommand>,
    pub team: Vec<NativeEffectCommand>,
    pub age_passive: [Vec<NativeEffectCommand>; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeKind {
    Building,
    Unit,
    Tech,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CivilisationTreeNode {
    pub id: u16,
    pub name: String,
    pub kind: TreeKind,
    pub available: bool,
    pub age: Option<u8>,
    pub building: Option<u16>,
    pub link: Option<u16>,
    pub link_kind: Option<String>,
    pub trigger_tech: Option<u16>,
    pub node_type: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeObject {
    pub unit_class: i16,
    pub hp: i16,
    pub los_hundredths: i32,
    /// The DAT collision dimensions on each axis, in hundredths of a tile.
    pub footprint_hundredths: [i32; 2],
    pub garrison: u8,
    pub housing: u16,
    pub enabled: bool,
    pub death_millis: Option<u16>,
    pub speed_hundredths: Option<i32>,
    pub cost: Stockpile,
    pub locations: Vec<NativeLocation>,
    /// DAT research initiated on building creation, despite the pack field name.
    /// The extractor does not follow this reference when collecting tree cards.
    pub required_tech: Option<u16>,
    pub combat: Option<NativeCombat>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeCombat {
    pub base_armour: i16,
    pub attacks: Vec<(i16, i16)>,
    pub armours: Vec<(i16, i16)>,
    pub reload_centiseconds: i32,
    pub range_hundredths: i32,
    pub min_range_hundredths: i32,
    pub blast: NativeBlast,
    pub accuracy: u8,
    pub projectile: Option<ImportedProjectile>,
    pub windup_millis: Option<u16>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLocation {
    pub building: i16,
    pub seconds: i16,
    pub button: u8,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeResearch {
    pub cost: Stockpile,
    pub locations: Vec<NativeLocation>,
    pub prerequisites: Vec<u16>,
    pub required_count: u16,
    /// Ordered operation and operands from the native effect table.
    pub commands: Vec<NativeEffectCommand>,
}

impl NativeResearch {
    pub fn upgrades(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        upgrade_pairs(&self.commands)
    }

    pub fn enables(&self) -> impl Iterator<Item = u16> + '_ {
        self.commands.iter().filter_map(|&(op, id, enabled, _, _)| {
            (op == 2 && enabled == 1)
                .then(|| u16::try_from(id).ok())
                .flatten()
        })
    }
}

pub(super) fn upgrade_pairs(
    commands: &[NativeEffectCommand],
) -> impl Iterator<Item = (u16, u16)> + '_ {
    commands.iter().filter_map(|&(op, from, to, _, _)| {
        if op != 3 {
            return None;
        }
        Some((u16::try_from(from).ok()?, u16::try_from(to).ok()?))
    })
}
