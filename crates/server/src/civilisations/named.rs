//! The catalogue a game is played and read with. Files written for others name each realm's
//! civilisation by id and this catalogue by its hash (`aoe_simulation::CivilisationRefs`); they
//! never hold its rules, so loading them takes the same catalogue.
use super::catalog::Catalog;
use aoe_core::PlayerId;
use aoe_simulation::{CivilisationRefs, GameWorld, StageList, civilisation::CivilisationRules};
use std::{path::Path, sync::Arc};

/// A loaded catalogue, cheap to hand around.
#[derive(Clone)]
pub struct Civilisations(Arc<Catalog>);

impl PartialEq for Civilisations {
    fn eq(&self, other: &Self) -> bool {
        self.hash() == other.hash()
    }
}

impl Eq for Civilisations {}

impl std::fmt::Debug for Civilisations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Civilisations({})", self.hex())
    }
}

impl Civilisations {
    pub fn load(path: &Path) -> Result<Self, String> {
        Catalog::load(path).map(|catalog| Self(Arc::new(catalog)))
    }

    /// The server's own `local-assets/civilisations.json`; none when it is not there.
    pub fn installed() -> Result<Option<Self>, String> {
        crate::Config::civilisation_pack_from_env()
            .map(|path| Self::load(&path))
            .transpose()
    }

    pub fn hash(&self) -> [u8; 32] {
        self.0.hash
    }

    pub fn hex(&self) -> String {
        self.0.hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Every civilisation here, by id, with its name.
    pub fn names(&self) -> impl Iterator<Item = (u16, &str)> {
        let civs = self.0.civs.iter();
        civs.filter_map(|(&id, (_, rules))| Some((id, rules.name()?)))
    }

    /// Gives seats of an empty world their civilisation, for a scene that is staged.
    pub fn seat(&self, world: &mut GameWorld, seats: Vec<(PlayerId, u16)>) -> Result<(), String> {
        let refs = CivilisationRefs {
            catalogue: self.hex(),
            seats,
        };
        install(world, Some(&refs), Some(self))
    }

    pub(crate) fn catalog(&self) -> &Catalog {
        &self.0
    }

    /// The rules of the seats of `refs`, which must be of this catalogue.
    pub(crate) fn rules(
        &self,
        refs: &CivilisationRefs,
    ) -> Result<Vec<(PlayerId, CivilisationRules)>, String> {
        if refs.catalogue != self.hex() {
            return Err(format!(
                "this file names civilisations of catalogue {}, the one here is {}",
                refs.catalogue,
                self.hex()
            ));
        }
        refs.seats
            .iter()
            .map(|&(player, id)| {
                let (_, rules) = self
                    .0
                    .civs
                    .get(&id)
                    .ok_or_else(|| format!("unknown civilisation {id}"))?;
                Ok((player, rules.clone()))
            })
            .collect()
    }
}

/// Each seat's rules, as the catalogue gives them.
pub(crate) type SeatRules = Vec<(PlayerId, CivilisationRules)>;

/// What a load of `refs` installs: the rules from the catalogue `given`, else the installed one.
/// Without a catalogue it fails; only `AOE_CIVILISATIONS=0` plays the general civilisation
/// instead, and says so.
pub(crate) fn resolve(
    refs: &CivilisationRefs,
    given: Option<&Civilisations>,
) -> Result<Option<(Civilisations, SeatRules)>, String> {
    let found = match given {
        Some(given) => given.clone(),
        None if std::env::var("AOE_CIVILISATIONS").as_deref() == Ok("0") => {
            eprintln!(
                "civilisations: AOE_CIVILISATIONS=0, every realm plays the general civilisation \
                 in place of its own"
            );
            return Ok(None);
        }
        None => Civilisations::installed()?.ok_or_else(|| {
            format!(
                "this file names civilisations of catalogue {} and there is no catalogue here \
                 (local-assets/civilisations.json)",
                refs.catalogue
            )
        })?,
    };
    let rules = found.rules(refs)?;
    Ok(Some((found, rules)))
}

/// Gives the seats of an empty world what `refs` names, before anything is placed on it. A seat
/// that has its civilisation already keeps it.
pub(crate) fn install(
    world: &mut GameWorld,
    refs: Option<&CivilisationRefs>,
    given: Option<&Civilisations>,
) -> Result<(), String> {
    let Some(refs) = refs else { return Ok(()) };
    if let Some((civilisations, rules)) = resolve(refs, given)? {
        for (player, rules) in rules {
            if world.civilisation_rules(player).is_none() {
                world
                    .set_civilisation_rules(player, rules)
                    .map_err(|error| error.to_string())?;
            }
        }
        world.set_civilisation_catalogue(civilisations.hash());
    }
    Ok(())
}

/// Refuses a list whose units or buildings only a civilisation has, where the seat that owns them
/// has none: the world would leave them out and the scene would not be the one stored.
pub(crate) fn playable(world: &GameWorld, list: &StageList) -> Result<(), String> {
    let none = |player| world.civilisation_rules(player).is_none();
    let units = list.units.iter();
    let buildings = list.buildings.iter();
    if units
        .map(|u| (u.player, u.kind.is_imported()))
        .chain(buildings.map(|b| (b.player, b.kind.is_imported())))
        .any(|(player, own)| own && none(player))
    {
        return Err(
            "this stored scene holds units or buildings only a civilisation has and there is no \
             catalogue here (local-assets/civilisations.json)"
                .to_owned(),
        );
    }
    Ok(())
}

impl crate::GameplayService {
    /// Makes the files of this match name its civilisations, when its save brought rules that
    /// the installed catalogue holds.
    pub async fn name_civilisations(&self) {
        adopt(&mut *self.world.write().await);
    }
}

/// Names the catalogue of a world whose rules came with a save, when the installed one holds
/// exactly those rules, so that a stage list made from it can name them.
fn adopt(world: &mut GameWorld) {
    if world.civilisation_catalogue().is_some() || world.seat_civilisations().next().is_none() {
        return;
    }
    let found = Civilisations::installed().ok().flatten();
    let held = found.filter(|civilisations| {
        world.seat_civilisations().all(|(_, rules)| {
            civilisations
                .0
                .civs
                .get(&rules.id())
                .map(|(_, known)| known)
                == Some(rules)
        })
    });
    match held {
        Some(civilisations) => world.set_civilisation_catalogue(civilisations.hash()),
        None => eprintln!(
            "civilisations: the save's are not those of a catalogue here; a list made from it \
             leaves them out"
        ),
    }
}
