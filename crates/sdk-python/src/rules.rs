//! The game's public cost and time tables, for planning.
use crate::enums::{Age, BuildingKind, Tech, UnitKind};
use pyo3::prelude::*;

type Cost = (u32, u32, u32, u32);

fn cost(stock: aoe_sdk::Stockpile) -> Cost {
    (stock.food, stock.wood, stock.gold, stock.stone)
}

/// `(food, wood, gold, stone)` to place a building (per segment for walls).
#[pyfunction]
fn building_cost(kind: BuildingKind) -> Cost {
    cost(aoe_sdk::rules::building_cost(kind.into()))
}

/// Seconds one villager needs to build it.
#[pyfunction]
fn build_seconds(kind: BuildingKind) -> u32 {
    aoe_sdk::rules::building_build_seconds(kind.into())
}

/// `(width, height)` of the footprint in tiles.
#[pyfunction]
fn building_size(kind: BuildingKind) -> (i32, i32) {
    let kind: aoe_sdk::BuildingKind = kind.into();
    (kind.side(), kind.depth())
}

/// Population a completed building houses.
#[pyfunction]
fn building_population(kind: BuildingKind) -> u16 {
    aoe_sdk::rules::building_population(kind.into())
}

/// The completed building that must exist before this one can be built.
#[pyfunction]
fn building_requires(kind: BuildingKind) -> Option<BuildingKind> {
    aoe_sdk::rules::building_requires(kind.into()).map(Into::into)
}

/// Whether villagers may construct this kind at all.
#[pyfunction]
fn building_buildable(kind: BuildingKind) -> bool {
    aoe_sdk::rules::building_buildable(kind.into())
}

/// Earliest age in which villagers may construct this kind.
#[pyfunction]
fn building_required_age(kind: BuildingKind) -> Age {
    aoe_sdk::rules::building_required_age(kind.into()).into()
}

/// Units a completed building can train.
#[pyfunction]
fn trainable(building: BuildingKind) -> Vec<UnitKind> {
    aoe_sdk::rules::trainable(building.into())
        .into_iter()
        .map(Into::into)
        .collect()
}

/// `(food, wood, gold, stone)` to queue a unit.
#[pyfunction]
fn unit_cost(kind: UnitKind) -> Cost {
    cost(aoe_sdk::rules::unit_cost(kind.into()))
}

#[pyfunction]
fn train_seconds(kind: UnitKind) -> u32 {
    aoe_sdk::rules::unit_train_seconds(kind.into())
}

/// `(food, wood, gold, stone)` to research a technology.
#[pyfunction]
fn tech_cost(tech: Tech) -> Cost {
    cost(aoe_sdk::rules::tech_cost(tech.into()))
}

/// Resources a villager carries per trip.
#[pyfunction]
fn villager_capacity() -> u16 {
    aoe_sdk::rules::villager_capacity()
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Technology>()?;
    module.add_class::<UnitProfile>()?;
    module.add_class::<Catalogue>()?;
    module.add_function(wrap_pyfunction!(training_options, module)?)?;
    module.add_function(wrap_pyfunction!(unit_profile, module)?)?;
    module.add_function(wrap_pyfunction!(unit_counter_bonus, module)?)?;
    module.add_function(wrap_pyfunction!(unit_building_bonus, module)?)?;
    module.add_function(wrap_pyfunction!(technologies, module)?)?;
    module.add_function(wrap_pyfunction!(market_quote, module)?)?;
    module.add_function(wrap_pyfunction!(building_cost, module)?)?;
    module.add_function(wrap_pyfunction!(build_seconds, module)?)?;
    module.add_function(wrap_pyfunction!(building_size, module)?)?;
    module.add_function(wrap_pyfunction!(building_population, module)?)?;
    module.add_function(wrap_pyfunction!(building_requires, module)?)?;
    module.add_function(wrap_pyfunction!(building_buildable, module)?)?;
    module.add_function(wrap_pyfunction!(building_required_age, module)?)?;
    module.add_function(wrap_pyfunction!(trainable, module)?)?;
    module.add_function(wrap_pyfunction!(unit_cost, module)?)?;
    module.add_function(wrap_pyfunction!(train_seconds, module)?)?;
    module.add_function(wrap_pyfunction!(tech_cost, module)?)?;
    module.add_function(wrap_pyfunction!(villager_capacity, module)?)?;
    Ok(())
}

/// Current public technology tree, without a separate Python rules table.
#[pyclass(frozen, get_all)]
#[derive(Clone)]
struct Technology {
    tech: Tech,
    building: BuildingKind,
    age: Age,
    prerequisite: Option<Tech>,
    building_count: usize,
    building_kinds: Vec<BuildingKind>,
    upgrades: Vec<UnitKind>,
    unlocks: Vec<UnitKind>,
    improves: Vec<UnitKind>,
    economic: bool,
}

#[pyfunction]
fn technologies() -> Vec<Technology> {
    aoe_sdk::rules::technologies().into_iter().map(|row| Technology {
        tech: row.tech.into(), building: row.building.into(), age: row.age.into(),
        prerequisite: row.prerequisite.map(Into::into), building_count: row.building_count,
        building_kinds: row.building_kinds.into_iter().map(Into::into).collect(),
        upgrades: row.upgrades.into_iter().map(Into::into).collect(),
        unlocks: row.unlocks.into_iter().map(Into::into).collect(),
        improves: row.improves.into_iter().map(Into::into).collect(),
        economic: row.economic,
    }).collect()
}

#[pyfunction]
fn market_quote(price: u16, buy: bool) -> u32 {
    aoe_sdk::rules::market_quote(price, buy)
}

/// Project a production building's public roster for an age and tech set.
#[pyfunction]
fn training_options(building: BuildingKind, age: Age, researched: Vec<Tech>) -> Vec<UnitKind> {
    let researched: Vec<_> = researched.into_iter().map(Into::into).collect();
    aoe_sdk::rules::training_options(building.into(), age.into(), &researched)
        .into_iter()
        .map(Into::into)
        .collect()
}

#[pyclass(frozen, get_all, module = "aoeworld")]
#[derive(Clone)]
struct UnitProfile {
    class_name: String,
    soldier: bool,
    strength: u64,
    line: UnitKind,
    age: Age,
    armed: bool,
    naval: bool,
    siege: bool,
}

#[pyfunction]
fn unit_profile(kind: UnitKind) -> UnitProfile {
    profile(aoe_sdk::rules::unit_profile(kind.into()))
}

fn profile(row: aoe_sdk::rules::UnitProfile) -> UnitProfile {
    UnitProfile {
        class_name: row.class.label().to_owned(),
        soldier: row.class.soldier_role().is_some(),
        strength: row.strength,
        line: row.line.into(),
        age: row.age.into(),
        armed: row.armed,
        naval: row.naval,
        siege: row.siege,
    }
}

#[pyfunction]
fn unit_counter_bonus(attacker: UnitKind, target: UnitKind) -> u16 {
    aoe_sdk::rules::unit_counter_bonus(attacker.into(), target.into())
}

#[pyfunction]
fn unit_building_bonus(attacker: UnitKind, target: BuildingKind) -> u16 {
    aoe_sdk::rules::unit_building_bonus(attacker.into(), target.into())
}

/// Public data returned for one seat by the game's rules and native routes.
#[pyclass(frozen, module = "aoeworld")]
struct Catalogue(aoe_sdk::rules::Catalogue);

fn native_technologies(techs: Vec<Tech>) -> Vec<aoe_sdk::Tech> {
    techs.into_iter().map(Into::into).collect()
}

#[pymethods]
impl Catalogue {
    #[new]
    fn new(rules: &[u8], native: &[u8]) -> PyResult<Self> {
        aoe_sdk::rules::Catalogue::decode(rules, native)
            .map(Self).map_err(pyo3::exceptions::PyValueError::new_err)
    }
    fn buildings(&self) -> Vec<BuildingKind> {
        self.0.buildings().into_iter().map(Into::into).collect()
    }
    fn building(&self, kind: BuildingKind) -> Option<(String, Option<u16>)> {
        self.0.building(kind.into()).map(|(name, portrait)| (name.to_owned(), portrait))
    }
    fn current_building(&self, kind: BuildingKind, researched: Vec<Tech>) -> Option<BuildingKind> {
        self.0.current_building(kind.into(), &native_technologies(researched)).map(Into::into)
    }
    fn build_place(&self, kind: BuildingKind) -> Option<u8> {
        self.0.build_place(kind.into())
    }
    fn train_place(&self, site: BuildingKind, kind: UnitKind) -> Option<u8> {
        self.0.train_place(site.into(), kind.into())
    }
    fn current(&self, kind: UnitKind, researched: Vec<Tech>) -> Option<UnitKind> {
        self.0.current(kind.into(), &native_technologies(researched)).map(Into::into)
    }
    fn trainable(&self, site: BuildingKind) -> Vec<UnitKind> {
        self.0.trainable(site.into()).into_iter().map(Into::into).collect()
    }
    fn training_options(&self, site: BuildingKind, age: Age, researched: Vec<Tech>) -> Vec<UnitKind> {
        self.0.training_options(site.into(), age.into(), &native_technologies(researched))
            .into_iter().map(Into::into).collect()
    }
    fn unit(&self, kind: UnitKind) -> Option<(String, Option<u16>, UnitProfile)> {
        self.0.unit(kind.into()).map(|(name, portrait, row)| (name.to_owned(), portrait, profile(row)))
    }
    fn unit_cost(&self, kind: UnitKind, researched: Vec<Tech>) -> Option<Cost> {
        self.0.unit_cost(kind.into(), &native_technologies(researched)).map(cost)
    }
    fn building_cost(&self, kind: BuildingKind, researched: Vec<Tech>) -> Option<Cost> {
        self.0.building_cost(kind.into(), &native_technologies(researched)).map(cost)
    }
}
