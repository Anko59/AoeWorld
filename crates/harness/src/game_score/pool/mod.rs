//! The pool of real places the benchmark plays on (#1109, step 4).
//!
//! `gates/benchmark/locations.json` names the places and the one recipe they share.
//! `make benchmark-pool` makes each place's map with the code of `make game-map`. It checks that
//! the map gives a good start (`make.rs`) and records each result in `gates/benchmark/pool.json`.
//! `make benchmark-pool-check` compares the pool with this code's map generator and says plainly
//! when they no longer match. It is a notice and fails nothing: only a machine that can fetch the
//! map sources can make the maps again. The maps themselves never leave a cache or the private
//! draft release `benchmark-pool` (docs/geodata/licences.md).
mod make;
#[cfg(test)]
mod tests;

pub(crate) use make::{Options as MakeOptions, run as make};

use aoe_map::{GENERATION_RECIPE_VERSION, MAP_SCHEMA_VERSION, UNSCULPTED_RECIPE_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{collections::BTreeSet, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) const LOCATIONS: &str = "gates/benchmark/locations.json";
pub(crate) const POOL: &str = "gates/benchmark/pool.json";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Locations {
    #[allow(dead_code)]
    doc: String,
    /// Every field of a map request but the centre (`aoe_map::MapRequest`).
    recipe: Map<String, Value>,
    pub(crate) places: Vec<Place>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Place {
    pub(crate) id: String,
    pub(crate) name: String,
    center_latitude_e7: i64,
    center_longitude_e7: i64,
}

impl Locations {
    pub(crate) fn parse(text: &str) -> std::result::Result<Self, String> {
        let locations: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let mut ids = BTreeSet::new();
        for place in &locations.places {
            let kebab = !place.id.is_empty()
                && place
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !kebab {
                return Err(format!(
                    "{}: an id is lower-case words joined by -",
                    place.id
                ));
            }
            if !ids.insert(place.id.as_str()) {
                return Err(format!("{}: listed twice", place.id));
            }
            let request = serde_json::to_vec(&locations.request(place))
                .map_err(|error| format!("{}: {error}", place.id))?;
            crate::game_map::parse_request(&request)
                .map_err(|error| format!("{}: {error}", place.id))?;
        }
        Ok(locations)
    }

    pub(crate) fn read(root: &Path) -> Result<Self> {
        Ok(Self::parse(&fs::read_to_string(root.join(LOCATIONS))?)?)
    }

    /// The map request of `place`: the shared recipe at its centre.
    pub(crate) fn request(&self, place: &Place) -> Value {
        let mut request = self.recipe.clone();
        request.insert(
            "center_latitude_e7".to_owned(),
            place.center_latitude_e7.into(),
        );
        request.insert(
            "center_longitude_e7".to_owned(),
            place.center_longitude_e7.into(),
        );
        Value::Object(request)
    }
}

/// What `make benchmark-pool` found, place by place, and the generator that made the maps.
#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pool {
    pub(crate) doc: String,
    pub(crate) schema_version: u16,
    pub(crate) generation_recipe_version: u16,
    pub(crate) places: Vec<Pooled>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pooled {
    pub(crate) id: String,
    /// The package's content hash; empty when the map could not be made.
    pub(crate) package_hash: String,
    /// A good start: every village placed on the main land and enough necks to fight over.
    pub(crate) good: bool,
    pub(crate) villages: usize,
    pub(crate) necks: usize,
    /// Why the start is not good; empty when it is.
    pub(crate) why: String,
}

impl Pool {
    pub(crate) fn read(root: &Path) -> Result<Self> {
        Ok(serde_json::from_str(&fs::read_to_string(root.join(POOL))?)?)
    }
}

/// Whether the pool still matches the generator, and the sentence that says so.
pub(crate) fn verdict(locations: &Locations, pool: &Pool) -> (bool, String) {
    let remake = "run `make benchmark-pool` on a machine that can fetch the map sources \
                  (docs/scale/benchmark-locations.md)";
    // A map keeps the ground of its own recipe, so a pool lasts as long as the game plays that recipe.
    let played = [GENERATION_RECIPE_VERSION, UNSCULPTED_RECIPE_VERSION];
    if pool.schema_version != MAP_SCHEMA_VERSION
        || !played.contains(&pool.generation_recipe_version)
    {
        return (
            false,
            format!(
                "The benchmark map pool was made by map schema {} recipe {}, and this code makes \
                 schema {MAP_SCHEMA_VERSION} recipe {GENERATION_RECIPE_VERSION}: the pool no \
                 longer matches the map generator; {remake}.",
                pool.schema_version, pool.generation_recipe_version
            ),
        );
    }
    let pooled: BTreeSet<&str> = pool.places.iter().map(|p| p.id.as_str()).collect();
    let missing: Vec<&str> = locations
        .places
        .iter()
        .map(|place| place.id.as_str())
        .filter(|id| !pooled.contains(id))
        .collect();
    if !missing.is_empty() {
        return (
            false,
            format!(
                "The benchmark map pool has no map for {} of the places of {LOCATIONS} ({}); {remake}.",
                missing.len(),
                missing.join(", ")
            ),
        );
    }
    let good = pool.places.iter().filter(|place| place.good).count();
    if pool.generation_recipe_version != GENERATION_RECIPE_VERSION {
        return (
            true,
            format!(
                "The benchmark pool stays playable on schema {MAP_SCHEMA_VERSION} recipe {}. \
                 {good} of {} places give a good start. This pool does not test new maps on recipe {GENERATION_RECIPE_VERSION}.",
                pool.generation_recipe_version,
                pool.places.len()
            ),
        );
    }
    (
        true,
        format!(
            "The benchmark map pool matches the map generator (schema {MAP_SCHEMA_VERSION} recipe \
             {}): {good} of {} places give a good start.",
            pool.generation_recipe_version,
            pool.places.len()
        ),
    )
}

/// `make benchmark-pool-check`: one line, a warning annotation in GitHub Actions when the pool no
/// longer matches. Never fails for that: the maps can only be made again where sources download.
pub(crate) fn check(root: &Path) -> Result<()> {
    let pool = Pool::read(root)?;
    let (matches, line) = verdict(&Locations::read(root)?, &pool);
    // Keep the CI warning when fresh generation and the fixed benchmark differ.
    let current = matches && pool.generation_recipe_version == GENERATION_RECIPE_VERSION;
    if !current && std::env::var_os("GITHUB_ACTIONS").is_some() {
        println!("::warning title=Benchmark map pool::{line}");
    } else {
        println!("{line}");
    }
    Ok(())
}
