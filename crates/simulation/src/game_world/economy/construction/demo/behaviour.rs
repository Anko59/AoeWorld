//! Paused, reproducible playtest encounters; commands and clocks stay ordinary.
use super::kingdom::{clear_kingdom_plot, kingdom_position, kingdom_water_package};
use crate::{AnimalKind, BuildingKind, EconomyError, GameWorld, Stockpile, Tech, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect};
use aoe_map::{ResourceKind, ResourceNode};

#[derive(Clone, Copy, Debug)]
pub enum BehaviourScene {
    TownCenter,
    Wolf,
    Deer,
    Hunt,
    Camps,
    Bridge,
    Regrowth(u32),
    /// A hunter's deer is nearly spent beside a cramped group of live deer.
    HuntGroup,
    /// A house is nearly finished with another foundation a few tiles away.
    BuildNear,
}

impl GameWorld {
    pub fn behaviour_demo(
        seed: Seed,
        scene: BehaviourScene,
    ) -> Result<(Self, EntityId), EconomyError> {
        let (package, elevation, water) = Self::behaviour_environment(seed, scene)?;
        let mut w = Self::from_prepared_map(package, elevation, water, Vec::new(), Vec::new())?;
        w.set_fog_disabled(true);
        if matches!(scene, BehaviourScene::Hunt) {
            w.config.tick_hz = 5;
        } else if let BehaviourScene::Regrowth(tick_hz) = scene {
            w.set_tick_hz(tick_hz);
        }
        clear_kingdom_plot(&mut w, TileRect::from_xywh(80, 80, 90, 90))?;
        let home = w.place_town_center(PlayerId(0), TileCoord::new(100, 100))?;
        w.complete_research(PlayerId(0), Tech::FeudalAge, &mut Vec::new());
        w.complete_research(PlayerId(0), Tech::CastleAge, &mut Vec::new());
        w.economy
            .players
            .get_mut(&PlayerId(0))
            .ok_or(EconomyError::UnknownEntity)?
            .stockpile = Stockpile {
            food: 10_000,
            wood: 10_000,
            gold: 10_000,
            stone: 10_000,
        };
        let start = if matches!(scene, BehaviourScene::Wolf) {
            TileCoord::new(134, 128)
        } else if matches!(scene, BehaviourScene::Bridge) {
            (80..128)
                .rev()
                .map(|x| TileCoord::new(x, 129))
                .find(|tile| w.tile_free(*tile))
                .ok_or(EconomyError::InvalidFootprint)?
        } else if matches!(scene, BehaviourScene::HuntGroup | BehaviourScene::BuildNear) {
            // Beside the Town Center, where the play camera opens.
            TileCoord::new(104, 101)
        } else {
            TileCoord::new(127, 129)
        };
        let worker = w.spawn_villager(PlayerId(0), kingdom_position(start)?)?;
        match scene {
            BehaviourScene::TownCenter => {
                w.demo_tree(TileCoord::new(124, 129))?;
                let tc = w.issue_build(
                    PlayerId(0),
                    &[worker],
                    BuildingKind::TownCenter,
                    TileCoord::new(128, 128),
                    false,
                )?;
                w.start_foundation(tc)?;
                let b = w.building_mut(tc).ok_or(EconomyError::UnknownEntity)?;
                b.work_done = b.work_total - 3 * 60;
                b.hp = (u64::from(b.max_hp) * b.work_done / b.work_total) as u16;
            }
            BehaviourScene::Wolf => {
                w.insert_building(
                    PlayerId(0),
                    BuildingKind::House,
                    TileRect::from_xywh(129, 127, 2, 2),
                    true,
                )?;
                // Position setup only; the encounter begins through a hunt order.
                let wolf = w.spawn_animal(
                    AnimalKind::Wolf,
                    kingdom_position(TileCoord::new(125, 128))?,
                )?;
                w.issue_hunt(PlayerId(0), &[worker], wolf)?;
            }
            BehaviourScene::Deer => {
                w.spawn_animal(
                    AnimalKind::Deer,
                    kingdom_position(TileCoord::new(130, 129))?,
                )?;
            }
            BehaviourScene::Hunt => {
                let deer = w.spawn_animal(
                    AnimalKind::Deer,
                    kingdom_position(TileCoord::new(131, 129))?,
                )?;
                // One ordinary shot will kill this wounded deer, exposing the
                // transition to the retained death and carcass without a cut.
                w.strike_animal(deer, worker, 2);
                w.issue_hunt(PlayerId(0), &[worker], deer)?;
            }
            BehaviourScene::Bridge => {}
            BehaviourScene::HuntGroup => {
                // Two spawn herds in one cramped group: the spent deer's own
                // herdmate stands farthest off, another herd's deer nearest.
                let deer = |w: &mut Self, x, y| {
                    w.spawn_animal(AnimalKind::Deer, kingdom_position(TileCoord::new(x, y))?)
                };
                let spent = deer(&mut w, 105, 99)?;
                let herdmate = deer(&mut w, 110, 96)?;
                let near = [deer(&mut w, 106, 97)?, deer(&mut w, 107, 100)?];
                w.register_herd(AnimalKind::Deer, &[spent, herdmate]);
                w.register_herd(AnimalKind::Deer, &near);
                w.issue_hunt(PlayerId(0), &[worker], spent)?;
                w.strike_animal(spent, worker, u16::MAX);
                // The carcass settles before it can be spent down.
                for _ in 0..25 {
                    w.advance();
                }
                w.leave_carcass_food(spent, 2)?;
            }
            BehaviourScene::BuildNear => {
                let house = w.issue_build(
                    PlayerId(0),
                    &[worker],
                    BuildingKind::House,
                    TileCoord::new(106, 98),
                    false,
                )?;
                w.start_foundation(house)?;
                let b = w.building_mut(house).ok_or(EconomyError::UnknownEntity)?;
                b.work_done = b.work_total - 3 * 20;
                b.hp = (u64::from(b.max_hp) * b.work_done / b.work_total) as u16;
                w.insert_building(
                    PlayerId(0),
                    BuildingKind::House,
                    TileRect::from_xywh(110, 97, 2, 2),
                    false,
                )?;
            }
            BehaviourScene::Regrowth(_) => w.prepare_regrowth_demo(worker)?,
            BehaviourScene::Camps => {
                w.insert_building(
                    PlayerId(0),
                    BuildingKind::LumberCamp,
                    TileRect::from_xywh(123, 128, 2, 2),
                    true,
                )?;
                w.insert_building(
                    PlayerId(0),
                    BuildingKind::LumberCamp,
                    TileRect::from_xywh(140, 128, 2, 2),
                    true,
                )?;
                w.demo_tree(TileCoord::new(144, 129))?;
                let steward = w.spawn_kind(
                    PlayerId(0),
                    UnitKind::Steward,
                    kingdom_position(TileCoord::new(99, 100))?,
                )?;
                w.issue_garrison(PlayerId(0), steward, home)?;
            }
        }
        w.remember_visible_buildings();
        Ok((w, worker))
    }

    pub fn behaviour_environment(
        seed: Seed,
        scene: BehaviourScene,
    ) -> Result<
        (
            aoe_map::MapPackage,
            Vec<aoe_map::ElevationPage>,
            Vec<aoe_map::WaterPage>,
        ),
        EconomyError,
    > {
        kingdom_water_package(
            seed,
            15_360,
            if matches!(scene, BehaviourScene::Bridge) {
                behaviour_water()
            } else {
                Vec::new()
            },
        )
    }

    fn prepare_regrowth_demo(&mut self, worker: EntityId) -> Result<(), EconomyError> {
        let crate::Terrain::Map { generator, overlay } = &mut self.terrain else {
            return Err(EconomyError::InvalidResource);
        };
        let origin = (118..132)
            .flat_map(|y| (113..123).map(move |x| TileCoord::new(x, y)))
            .find(|at| {
                (0..4).all(|dy| {
                    (0..4).all(|dx| {
                        let tile = TileCoord::new(at.x + dx, at.y + dy);
                        generator
                            .tile_and_node_with_cancel(tile, &|| false)
                            .ok()
                            .flatten()
                            .is_some_and(|(ground, node)| ground.passable && node.is_none())
                    })
                })
            })
            .ok_or(EconomyError::InvalidResource)?;
        let mut cut = Vec::new();
        for dy in 0..4 {
            for dx in 0..4 {
                let tile = TileCoord::new(origin.x + dx, origin.y + dy);
                let tree = ResourceNode::starting(tile, ResourceKind::Wood)
                    .ok_or(EconomyError::InvalidResource)?;
                overlay
                    .insert_starting_resource(generator, tree)
                    .map_err(|_| EconomyError::InvalidResource)?;
                if dx >= 2 {
                    cut.push(tree.id);
                }
            }
        }
        // Cut the outer two columns before filming. Their normal timers are
        // the only source of new trees after the camera starts.
        for id in cut {
            self.deplete_resource(id, u16::MAX)
                .map_err(|_| EconomyError::InvalidResource)?;
        }

        let sites: Vec<_> = (125..=133)
            .step_by(2)
            .flat_map(|y| (135..=143).step_by(2).map(move |x| TileCoord::new(x, y)))
            .filter(|&tile| self.tile_free(tile))
            .take(4)
            .collect();
        if sites.len() != 4 {
            return Err(EconomyError::InvalidFootprint);
        }
        let mut herd = Vec::new();
        for tile in sites {
            herd.push(self.spawn_animal(AnimalKind::Deer, kingdom_position(tile)?)?);
        }
        self.register_herd(AnimalKind::Deer, &herd);
        self.strike_animal(herd[0], worker, u16::MAX);
        Ok(())
    }

    /// Spend a carcass down to `food` so the filmed hunter finishes it soon.
    fn leave_carcass_food(&mut self, carcass: EntityId, food: u16) -> Result<(), EconomyError> {
        while self
            .animal(carcass)
            .is_some_and(|a| a.food_remaining > food)
        {
            self.deplete_carcass(carcass)
                .ok_or(EconomyError::InvalidResource)?;
        }
        Ok(())
    }

    fn demo_tree(&mut self, near: TileCoord) -> Result<(), EconomyError> {
        let crate::Terrain::Map { generator, overlay } = &mut self.terrain else {
            return Err(EconomyError::InvalidResource);
        };
        for dx in 0..4 {
            let tile = TileCoord::new(near.x + dx, near.y);
            let node = ResourceNode::starting(tile, ResourceKind::Wood)
                .ok_or(EconomyError::InvalidResource)?;
            if overlay.insert_starting_resource(generator, node).is_ok() {
                self.resource_collision_changed();
                return Ok(());
            }
        }
        Err(EconomyError::InvalidResource)
    }
}

fn behaviour_water() -> Vec<aoe_map::WaterPage> {
    let mut pages = Vec::new();
    let mut axis = 64_usize;
    loop {
        let fine = pages.is_empty();
        pages.push(aoe_map::WaterPage {
            level: pages.len() as u8,
            x: 0,
            y: 0,
            width: axis as u8,
            height: axis as u8,
            ocean_coverage_percent: (0..axis * axis)
                .map(|i| if fine && i % axis == 32 { 100 } else { 0 })
                .collect(),
            inland_coverage_percent: vec![0; axis * axis],
        });
        if axis == 1 {
            break;
        }
        axis /= 2;
    }
    pages
}
