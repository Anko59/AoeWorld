//! Allocate the same food and danger on the sites that actually fitted.
//! The first pass has already reserved every guaranteed herd and predator.
use super::habitat::{Habitat, Region, pick};
use crate::{GameWorld, Terrain};
use aoe_core::{AnimalKind, AnimalRole, EntityId, TileCoord, WorldPosition};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Kit {
    flocks: Vec<Vec<EntityId>>,
    game: Vec<EntityId>,
    quarry: Vec<EntityId>,
    predator: Vec<EntityId>,
    pub spare: Vec<TileCoord>,
}

/// On a compressed world map even adjacent village bands can lie in
/// different habitats. The site of a herd decides its own geography.
struct Sites {
    flocks: Vec<Option<Habitat>>,
    game: Option<Habitat>,
    quarry: Option<Habitat>,
    predator: Option<Habitat>,
}

struct Population {
    flocks: Vec<Vec<AnimalKind>>,
    game: Vec<AnimalKind>,
    quarry: Vec<AnimalKind>,
    predator: Vec<AnimalKind>,
}

impl Kit {
    pub fn record(&mut self, kind: AnimalKind, members: Vec<EntityId>) {
        match kind.role() {
            AnimalRole::Herdable => self.flocks.push(members),
            AnimalRole::Prey => self.game = members,
            AnimalRole::Quarry => self.quarry = members,
            AnimalRole::Predator => self.predator = members,
        }
    }

    pub fn settle(mut self, world: &mut GameWorld, center: TileCoord) {
        let local = |ids: &[EntityId]| {
            let Terrain::Map { generator, .. } = &world.terrain else {
                return None;
            };
            if !generator.has_biome_field() {
                return None;
            }
            let tile = ids
                .first()
                .and_then(|id| world.animal(*id))?
                .position
                .tile_floor();
            Habitat::at(generator, tile)
        };
        let sites = Sites {
            flocks: self.flocks.iter().map(|ids| local(ids)).collect(),
            game: local(&self.game),
            quarry: local(&self.quarry),
            predator: local(&self.predator),
        };
        let seed = world.start_roll(center, 216);
        let available = world
            .limits()
            .animals
            .saturating_sub(world.wildlife.animals.len());
        let mut population = self.plan(&sites, seed, available);
        // Probe only the extra sites this particular exchange needs.
        let requested = population.game.len() - self.game.len();
        let spare: Vec<_> = self
            .spare
            .iter()
            .copied()
            .filter(|&t| !world.living_animal_at(t))
            .filter_map(|t| WorldPosition::from_tile_center(t).ok())
            .take(requested)
            .collect();
        if spare.len() < requested {
            population = self.plan(&sites, seed, spare.len());
        }
        // Additional animals use only the recruit ID space. They never shift
        // a village's unit IDs or claim a guaranteed animal's ground.
        let mut extra = Vec::new();
        for (&kind, &at) in population.game[self.game.len()..].iter().zip(&spare) {
            let Ok(id) = world.spawn_herd_recruit(kind, at) else {
                break;
            };
            extra.push((id, at));
        }
        if extra.len() + self.game.len() != population.game.len() {
            for (id, pos) in extra {
                world.drop_animal(id, super::cell(pos));
            }
            population = self.plan(&sites, seed, 0);
        } else {
            self.game.extend(extra.into_iter().map(|(id, _)| id));
        }
        for (members, kinds) in self.flocks.into_iter().zip(population.flocks) {
            bind(world, members, kinds);
        }
        bind(world, self.game, population.game);
        bind(world, self.quarry, population.quarry);
        bind(world, self.predator, population.predator);
    }

    fn plan(&self, sites: &Sites, roll: u64, spare: usize) -> Population {
        use AnimalKind::*;
        let mut plan = Population {
            flocks: self
                .flocks
                .iter()
                .enumerate()
                .map(|(i, ids)| {
                    let kind = sites.flocks[i]
                        .map_or(Sheep, |h| h.livestock(roll.rotate_right(8 * i as u32)));
                    vec![kind; ids.len()]
                })
                .collect(),
            game: vec![sites.game.map_or(Deer, |h| h.game(roll.rotate_right(21))); self.game.len()],
            quarry: vec![sites.quarry.map_or(Boar, Habitat::quarry); self.quarry.len()],
            predator: vec![
                sites
                    .predator
                    .map_or(Wolf, |h| h.predator(roll.rotate_right(27)));
                self.predator.len()
            ],
        };
        if let Some(h) = sites.game {
            plan.exchange(sites, h, roll, spare);
            if plan.game.len() - self.game.len() < spare
                && roll.is_multiple_of(3)
                && let Some(kind) = h.ambient(roll.rotate_right(43))
            {
                plan.game.push(kind);
            }
        }
        plan
    }
}

impl Population {
    fn exchange(&mut self, sites: &Sites, h: Habitat, roll: u64, spare: usize) {
        use AnimalKind::*;
        let hen = pick([ChickenA, ChickenB, ChickenC], roll.rotate_right(11));
        let small = h.small_game(roll.rotate_right(39));
        // Keep even the immediately available food unchanged: 150 + 75 + 75.
        if roll & 1 == 0
            && let Some(flock) = self.flocks.first_mut().filter(|f| f.len() >= 3)
            && let Some(home) = sites.flocks[0]
        {
            flock[..3].copy_from_slice(&[home.cattle(roll.rotate_right(32)), hen, hen]);
        }
        let outer = self
            .flocks
            .get_mut(1)
            .filter(|f| f.len() == 2)
            .zip(sites.flocks.get(1).copied().flatten());
        let game = self.game.len();
        // Mixed game recipes require both sites to support that regional group.
        let quarry = sites
            .quarry
            .filter(|q| q.region == h.region)
            .map_or(0, |_| self.quarry.len());
        match h.region {
            // 2 × 400 + 85 + 75 = 2 × 340 + 2 × 140.
            Region::Monsoon if quarry >= 2 && game >= 2 && roll & 2 == 0 => {
                self.quarry[..2].fill(AsianElephant);
                self.game[..2].copy_from_slice(&[Peacock, small]);
            }
            // 3 × 400 + 4 × 75 = 3 × 340 + 2 × 140 + 2 × 100.
            Region::Africa | Region::Monsoon | Region::Islands if quarry >= 3 && game >= 2 => {
                let Some((flock, _)) = outer else { return };
                self.quarry[..3].fill(if h.region == Region::Africa {
                    pick([Elephant, Rhinoceros], roll.rotate_right(17))
                } else {
                    AsianElephant
                });
                self.game[..2].fill(small);
                flock.fill(hen);
            }
            // 3 × 300 + 4 × 75 + 2 × 150 = 3 × 340 + 2 × 140 + 2 × 100.
            Region::NorthAmerica
                if quarry >= 3
                    && game >= 2
                    && spare >= 2
                    && sites.quarry.is_some_and(|q| {
                        matches!(
                            q.biome,
                            aoe_map::Biome::Desert
                                | aoe_map::Biome::Steppe
                                | aoe_map::Biome::Savanna
                        )
                    }) =>
            {
                let Some((flock, site)) = outer else { return };
                self.quarry[..3].fill(Javelina);
                self.game[..2].fill(small);
                self.game.extend([small; 2]);
                flock.fill(site.cattle(roll.rotate_right(32)));
            }
            // 8 × 75 + 2 × 150 = 5 × 140 + 2 × 100.
            Region::Arctic
            | Region::Temperate
            | Region::NorthernForest
            | Region::CentralAsia
            | Region::Mediterranean
            | Region::DryBelt
            | Region::NorthAmerica
                if game >= 5 && spare >= 3 && roll & 6 == 2 && !h.coast =>
            {
                let Some((flock, site)) = outer else { return };
                self.game[..5].fill(small);
                self.game.extend([small; 3]);
                flock.fill(site.cattle(roll.rotate_right(32)));
            }
            _ => {}
        }
    }
}

/// A mixed patch registers one birth clock per species. Only the species
/// changes during seeding, before any observer, order or damage can exist.
fn bind(world: &mut GameWorld, members: Vec<EntityId>, kinds: Vec<AnimalKind>) {
    let mut groups = BTreeMap::<AnimalKind, Vec<EntityId>>::new();
    for (id, kind) in members.into_iter().zip(kinds) {
        if let Some(animal) = world.wildlife.animals.get_mut(&id) {
            animal.state.kind = kind;
            animal.state.hp = kind.rules().hp;
            animal.state.food_remaining = kind.rules().food;
            groups.entry(kind).or_default().push(id);
        }
    }
    for (kind, group) in groups {
        world.register_herd(kind, &group);
    }
}
