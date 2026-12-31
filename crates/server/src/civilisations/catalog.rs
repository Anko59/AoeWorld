use super::{Civilisation, CivilisationPack, homelands::SeatCivilisations};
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
    /// BLAKE3 of the catalogue file: what files name it by.
    pub(super) hash: [u8; 32],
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
        let mut catalog = Self::from_pack(pack, directory.join("civilisation-emblems"))?;
        catalog.hash = *blake3::hash(&bytes).as_bytes();
        Ok(catalog)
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
            let rules = civilisation.compiled(&slots[civilisation.era.as_str()])?;
            rules
                .validate()
                .map_err(|error| format!("civilisation {id}: {error}"))?;
            if civs.insert(id, rules).is_some() {
                return Err(format!("duplicate civilisation {id}"));
            }
        }
        drop(slots);
        for civilisation in &pack.civilisations {
            if super::homelands::homeland(&civilisation.name).is_none() {
                tracing::warn!(
                    name = %civilisation.name,
                    "civilisation has no homeland; seats take it only by choice"
                );
            }
        }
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
            hash: [0; 32],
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
                "choose a civilisation or Homeland for each of the {seats} seats"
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

    /// Call after validating the request. Seats keep an explicit choice; the
    /// others take their homeland's civilisation from the chosen ruleset once
    /// their start is known (`SeatCivilisations::shared_out`).
    pub(crate) fn seats(&self, choices: Option<&[Option<u16>]>, seats: usize) -> SeatCivilisations {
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
        let roster = self
            .civs
            .values()
            .filter(|(civ, _)| civ.era == era)
            .map(|(_, rules)| rules.clone())
            .collect();
        let chosen = (0..seats)
            .map(|seat| {
                let id = choices.and_then(|choices| choices.get(seat).copied().flatten())?;
                Some(self.civs[&id].1.clone())
            })
            .collect();
        SeatCivilisations { chosen, roster }
    }

    /// The compiled rules of the civilisations `ids`, in order.
    #[cfg(test)]
    pub(crate) fn chosen(&self, ids: &[u16]) -> Vec<CivilisationRules> {
        ids.iter().map(|id| self.civs[id].1.clone()).collect()
    }
}

impl Civilisation {
    /// The rules of a civilisation that already holds its match-start bonuses.
    pub(super) fn compiled(
        &self,
        slots: &super::imported::Slots,
    ) -> Result<CivilisationRules, String> {
        let mut rules = CivilisationRules::new(self.id);
        rules.set_name(self.name.clone());
        self.apply_passive_economy(&mut rules);
        self.compile_catalogue(slots, &mut rules)?;
        Ok(rules)
    }
}

fn hex_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// League study material, built exclusively from the public Player interface.
/// Neither the source pack, graphics nor private import records are exported.
pub fn study_trees(path: &Path) -> Result<BTreeMap<String, String>, String> {
    use aoe_map::ResourceKind::{Food, Gold, Stone, Wood};
    use aoe_sdk::rules::{Civilisation, GatherSource::*};
    use std::fmt::Write as _;

    let mut trees = BTreeMap::new();
    for (_, (entry, rules)) in Catalog::load(path)?.civs {
        let civ = Civilisation::from_rules(rules);
        let mut tree = format!("{} {} {:?}\n", civ.id(), entry.era, civ.starting_scout());
        for source in [
            Resource(Food),
            Resource(Wood),
            Resource(Gold),
            Resource(Stone),
            Farm,
            Hunt,
            Herd,
            ShoreFish,
            FishingShip,
        ] {
            let _ = write!(tree, "{} ", civ.gather_multiplier(source));
        }
        tree.push('\n');
        for kind in aoe_sdk::UnitKind::CODES {
            if let Some(unit) = civ.unit(kind) {
                let _ = writeln!(
                    tree,
                    "{kind:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
                    unit.name,
                    unit.age,
                    unit.required,
                    unit.sites,
                    unit.effects,
                    civ.unit_cost(kind, &[]),
                    civ.unit_profile(kind),
                    civ.is_castle_unit(kind)
                );
            }
        }
        for kind in aoe_sdk::BuildingKind::CODES {
            if let Some(site) = civ.building(kind) {
                let _ = writeln!(
                    tree,
                    "{kind:?} {:?} {:?} {:?} {:?} {} {} {:?} {:?}",
                    site.name,
                    site.age,
                    site.required,
                    site.requires,
                    civ.building_available(kind),
                    site.hp,
                    site.footprint,
                    civ.building_cost(kind, &[])
                );
            }
        }
        for tech in civ.technologies() {
            let _ = writeln!(tree, "{tech:?} {:?}", civ.tech_cost(tech.tech, &[]));
        }
        trees.insert(entry.name, tree);
    }
    Ok(trees)
}
