use super::{Civilisation, CivilisationPack};
use aoe_simulation::civilisation::CivilisationRules;
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_PACK_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CIVILISATIONS: usize = 128;
pub(super) const MAX_EMBLEM_BYTES: u64 = 1024 * 1024;

pub(crate) struct Catalog {
    pub(super) civs: BTreeMap<u16, (Civilisation, CivilisationRules)>,
    pub(super) emblem_directory: PathBuf,
}

impl Catalog {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(MAX_PACK_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if bytes.len() as u64 > MAX_PACK_BYTES {
            return Err("civilisation catalogue exceeds 16 MiB".into());
        }
        let pack = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let directory = path.parent().ok_or("missing catalogue directory")?;
        Self::from_pack(pack, directory.join("civilisation-emblems"))
    }

    pub(super) fn from_pack(
        mut pack: CivilisationPack,
        emblem_directory: PathBuf,
    ) -> Result<Self, String> {
        if !hex_digest(&pack.dat_blake3)
            || !(1..=MAX_CIVILISATIONS).contains(&pack.civilisations.len())
        {
            return Err("invalid civilisation catalogue header".into());
        }
        for civilisation in &mut pack.civilisations {
            civilisation.apply_passive_objects()?;
        }
        let slots = super::imported::Slots::by_era(&pack.civilisations)?;
        let mut civs = BTreeMap::new();
        for civilisation in &pack.civilisations {
            let id = civilisation.id;
            if !matches!(civilisation.era.as_str(), "base" | "antiquity")
                || id == 0
                || civilisation.name.is_empty()
                || !civilisation
                    .emblem
                    .strip_suffix(".png")
                    .is_some_and(hex_digest)
            {
                return Err(format!("invalid civilisation catalogue entry {id}"));
            }
            let mut rules = civilisation.compile_rules();
            rules.set_name(civilisation.name.clone());
            civilisation.apply_passive_economy(&mut rules);
            civilisation.apply_team_sight(&mut rules);
            civilisation.apply_age_unit_effects(&mut rules);
            civilisation.compile_imported(&slots[civilisation.era.as_str()], &mut rules)?;
            rules
                .validate()
                .map_err(|error| format!("civilisation {id}: {error}"))?;
            if civs.insert(id, rules).is_some() {
                return Err(format!("duplicate civilisation {id}"));
            }
        }
        drop(slots);
        let civs = pack
            .civilisations
            .into_iter()
            .map(|civilisation| {
                let id = civilisation.id;
                let rules = civs
                    .remove(&id)
                    .ok_or_else(|| format!("missing civilisation rules for {id}"))?;
                Ok((id, (civilisation, rules)))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            civs,
            emblem_directory,
        })
    }

    pub(crate) fn validate(
        &self,
        choices: Option<&[Option<u16>]>,
        seats: usize,
    ) -> Result<(), String> {
        let Some(choices) = choices else {
            return Ok(());
        };
        if choices.len() != seats {
            return Err(format!(
                "choose a civilisation or Random for each of the {seats} seats"
            ));
        }
        if let Some(id) = choices
            .iter()
            .flatten()
            .find(|id| !self.civs.contains_key(id))
        {
            return Err(format!("unknown civilisation {id}"));
        }
        if let Some(era) = choices
            .iter()
            .flatten()
            .next()
            .map(|id| &self.civs[id].0.era)
            && choices
                .iter()
                .flatten()
                .any(|id| self.civs[id].0.era != *era)
        {
            return Err("choose civilisations from the same ruleset for one match".into());
        }
        Ok(())
    }

    /// Call after validating the request. Slot order and the match seed are
    /// the only inputs to Random, so replay and worker order cannot affect it.
    pub(crate) fn select(
        &self,
        choices: Option<&[Option<u16>]>,
        seats: usize,
        seed: u64,
    ) -> Vec<CivilisationRules> {
        let era = choices
            .into_iter()
            .flatten()
            .flatten()
            .next()
            .and_then(|id| self.civs.get(id))
            .map_or_else(
                || {
                    if self.civs.values().any(|(civ, _)| civ.era == "base") {
                        "base"
                    } else {
                        self.civs
                            .values()
                            .next()
                            .map_or("base", |(civ, _)| civ.era.as_str())
                    }
                },
                |(civ, _)| civ.era.as_str(),
            );
        let ids: Vec<_> = self
            .civs
            .values()
            .filter(|(civ, _)| civ.era == era)
            .map(|(civ, _)| civ.id)
            .collect();
        if ids.is_empty() {
            return Vec::new();
        }
        let mut random = crate::gameplay_match::Rng::new(seed);
        (0..seats)
            .map(|seat| {
                let drawn = ids[random.below(ids.len())];
                let id = choices
                    .and_then(|choices| choices.get(seat).copied().flatten())
                    .unwrap_or(drawn);
                self.civs[&id].1.clone()
            })
            .collect()
    }
}

fn hex_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
