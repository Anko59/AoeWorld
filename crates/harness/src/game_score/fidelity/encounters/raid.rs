//! A raid on working villagers. The same raiders go for the same Town Center.
//! Call the workers inside, let them out one minute later, then send two to repair it.
use super::super::BoxError;
use super::super::moments::{Cast, Moment};
use super::super::scene::Figures;
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_simulation::{BuildingKind, GameWorld, UnitKind, UnitTask, WorldSnapshot};
use std::collections::BTreeSet;

const REFUGE: u64 = 60;

pub(in super::super) fn working(task: UnitTask) -> bool {
    matches!(
        task,
        UnitTask::Gathering
            | UnitTask::Carrying
            | UnitTask::Returning
            | UnitTask::Farming
            | UnitTask::Hunting
            | UnitTask::Shepherding
    )
}

pub(in super::super) struct Raid {
    town: EntityId,
    owner: PlayerId,
    at: TileCoord,
    crew: Vec<EntityId>,
    enemies: Vec<EntityId>,
    inside: BTreeSet<EntityId>,
    last_hp: u16,
    restored: u64,
    back: Option<u64>,
    repair: bool,
}

impl Raid {
    pub fn prepare(start: &mut WorldSnapshot, moment: &Moment) -> Result<Self, BoxError> {
        let Cast::Town(owner, enemies) = &moment.cast else {
            return Err("missing raid".into());
        };
        let at = moment.place.min;
        let home = TileCoord::new(
            at.x + super::super::moments::AROUND,
            at.y + super::super::moments::AROUND,
        );
        let town = start
            .buildings
            .iter_mut()
            .find(|b| {
                b.kind == BuildingKind::TownCenter && b.player == *owner && b.footprint.min == home
            })
            .ok_or("missing raided Town Center")?;
        // Simulate damage already done before the alarm, even when the raiders have only just arrived.
        town.hp = town.hp.saturating_sub(town.hp / 4);
        let mut crew = Vec::new();
        for record in &start.units {
            let unit = &record.unit;
            if unit.kind == UnitKind::Villager
                && unit.player == *owner
                && unit.hp > 0
                && record.embarked_in.is_none()
                && record.garrison_in.is_none()
                && working(unit.task)
            {
                let tile = unit.position.tile_floor();
                crew.push(((tile.x - home.x).abs() + (tile.y - home.y).abs(), unit.id));
            }
        }
        crew.sort_unstable();
        Ok(Self {
            town: town.id,
            owner: *owner,
            at: home,
            crew: crew.into_iter().take(10).map(|p| p.1).collect(),
            enemies: enemies.clone(),
            inside: BTreeSet::new(),
            last_hp: town.hp,
            restored: 0,
            back: None,
            repair: false,
        })
    }

    pub fn begin(&self, world: &mut GameWorld) {
        for &enemy in &self.enemies {
            if let Some(unit) = world.unit(enemy) {
                let _ = world.issue_attack(unit.player, enemy, self.town);
            }
        }
        for &worker in &self.crew {
            let _ = world.issue_garrison(self.owner, worker, self.town);
        }
    }

    pub fn observe(&mut self, world: &mut GameWorld, second: u64) {
        if let Some(town) = world.building(self.town).filter(|b| b.player == self.owner) {
            self.restored += u64::from(town.hp.saturating_sub(self.last_hp));
            self.last_hp = town.hp;
            for held in &town.garrison {
                if self.crew.contains(&held.unit.id) {
                    self.inside.insert(held.unit.id);
                }
            }
            if second == REFUGE {
                for &worker in &self.crew {
                    if world
                        .issue_ungarrison(self.owner, self.town, Some(worker))
                        .is_err()
                    {
                        let _ = world.issue_stop(self.owner, worker);
                    }
                }
            }
            if second >= REFUGE && second.is_multiple_of(10) && !self.repair {
                let available: Vec<_> = self
                    .crew
                    .iter()
                    .copied()
                    .filter(|&id| {
                        world
                            .unit(id)
                            .is_some_and(|u| u.hp > 0 && u.player == self.owner)
                    })
                    .take(2)
                    .collect();
                if !available.is_empty() {
                    self.repair = world
                        .issue_construct(self.owner, &available, self.town)
                        .is_ok();
                }
            }
        }
        if second > REFUGE
            && self.inside.iter().any(|&id| {
                world
                    .unit(id)
                    .is_some_and(|u| u.player == self.owner && u.hp > 0 && working(u.task))
            })
        {
            self.back.get_or_insert(second - REFUGE);
        }
    }

    pub fn finish(self, world: &GameWorld, figures: &mut Figures) {
        let held = world
            .building(self.town)
            .is_some_and(|b| b.hp > 0 && b.player == self.owner);
        let nearby = self.enemies.iter().any(|&id| {
            world.unit(id).is_some_and(|u| {
                let p = u.position.tile_floor();
                u.hp > 0
                    && u.player != self.owner
                    && (p.x - self.at.x).abs().max((p.y - self.at.y).abs()) <= 12
            })
        });
        figures.insert("held".into(), f64::from(u8::from(held && !nearby)));
        figures.insert("stood".into(), f64::from(u8::from(held)));
        figures.insert("sheltered".into(), self.inside.len() as f64);
        figures.insert("called".into(), self.crew.len() as f64);
        figures.insert("repaired".into(), self.restored as f64);
        figures.insert("resumed".into(), f64::from(u8::from(self.back.is_some())));
        if let Some(delay) = self.back {
            figures.insert("back".into(), delay as f64);
        }
    }
}
