//! Explicit local showcase setup. All gameplay still uses the normal commands;
//! a one-Hz game clock under the server's 20-Hz ticker speeds this demo up 20x.
use crate::{BuildingKind, EconomyError, GameWorld, Stockpile};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig};

#[path = "demo/behaviour.rs"]
mod behaviour;
pub use behaviour::BehaviourScene;
#[path = "demo/coast.rs"]
mod coast;
#[path = "demo/imperial.rs"]
mod imperial;
#[path = "demo/kingdom.rs"]
mod kingdom;
#[path = "demo/late_depletion.rs"]
mod late_depletion;
#[path = "demo/late_game.rs"]
mod late_game;
#[path = "demo/steward/mod.rs"]
mod steward;
#[path = "demo/trade.rs"]
mod trade;
pub use late_game::{LateGameSeat, LateGameSeeded};
#[path = "demo/late_game_seats.rs"]
mod late_game_seats;
#[path = "demo/naval.rs"]
mod naval;
#[path = "demo/recovery.rs"]
mod recovery;
#[path = "demo/river.rs"]
mod river;
#[path = "demo/vassal_river.rs"]
mod vassal_river;
#[path = "demo/volley.rs"]
mod volley;
#[path = "demo/walk.rs"]
mod walk;

impl GameWorld {
    /// Local economy recordings isolate management from inherited raiders.
    fn isolate_economy_demo(&mut self, primary: EntityId) {
        let enemies: Vec<_> = self
            .units()
            .filter(|u| u.player != PlayerId(0))
            .map(|u| u.id)
            .collect();
        for id in enemies {
            self.kill_unit(self.lookup[&id]);
            self.remove_unit(id);
        }
        let wolves: Vec<_> = self
            .animals()
            .filter(|a| a.kind.is_predator())
            .map(|a| a.id)
            .collect();
        for id in wolves {
            self.strike_animal(id, primary, u16::MAX);
        }
    }

    /// Real-time art inspection encounter. Normal orders, weapon damage and
    /// death retention expose all hero poses without changing match rules.
    pub fn captain_appearance_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        use crate::UnitKind;
        use aoe_core::{CombatStance, WorldPosition};
        let config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        let mut world = Self::new(config)?;
        world.initialize_village(PlayerId(0), TileCoord::new(80, 128))?;
        let position = |x, y| {
            WorldPosition::from_tile_center(TileCoord::new(x, y))
                .map_err(|_| EconomyError::InvalidFootprint)
        };
        // A penned reserve cannot rescue the solo leader before the siege
        // volley. These are ordinary closed wall footprints.
        for y in 112..=116 {
            for x in 132..=138 {
                if x == 132 || x == 138 || y == 112 || y == 116 {
                    world.insert_building(
                        PlayerId(0),
                        BuildingKind::PalisadeWall,
                        TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )?;
                }
            }
        }
        for n in 0..14 {
            world.spawn_kind(
                PlayerId(0),
                UnitKind::Knight,
                position(133 + n % 5, 113 + n / 5)?,
            )?;
        }
        let captain = world.spawn_kind(PlayerId(0), UnitKind::Captain, position(128, 128)?)?;
        // The appearance proof exercises a player's solo attack; autonomous
        // retreat must not replace that explicit animation sequence.
        world.issue_captain_move(PlayerId(0), captain, position(128, 128)?)?;
        for (kind, x, y) in std::iter::once((UnitKind::BatteringRam, 142, 128))
            .chain((0..20).map(|n| (UnitKind::Mangonel, 145 + n / 5, 126 + n % 5)))
            .chain((0..5).map(|n| (UnitKind::LightCavalry, 148, 132 + n)))
        {
            let id = world.spawn_kind(PlayerId(1), kind, position(x, y)?)?;
            if kind != UnitKind::LightCavalry {
                world.issue_stance(PlayerId(1), &[id], CombatStance::StandGround)?;
            }
        }
        Ok((world, captain))
    }

    /// Four-times-clock Captain showcase: a Castle, unclaimed role-balanced
    /// soldiers and a distant enemy group. Training and all orders stay real.
    pub fn captain_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        Self::army_demo(seed, false)
    }

    fn army_demo(seed: Seed, campaign: bool) -> Result<(Self, EntityId), EconomyError> {
        use crate::UnitKind;
        let mut config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        config.tick_hz = 5;
        let mut world = Self::new(config)?;
        if campaign {
            let mut rules = crate::civilisation::CivilisationRules::new(1);
            rules.set_name("Britons".into());
            world
                .set_civilisation_rules(PlayerId(0), rules)
                .map_err(|_| EconomyError::InvalidTarget)?;
            world.initialize_village(PlayerId(1), TileCoord::new(190, 128))?;
        }
        let primary = world.initialize_village(PlayerId(0), TileCoord::new(80, 128))?;
        world.issue_move(
            primary,
            aoe_core::WorldPosition::from_tile_center(TileCoord::new(118, 138))
                .map_err(|_| EconomyError::InvalidFootprint)?,
        )?;
        world.complete_research(PlayerId(0), crate::Tech::FeudalAge, &mut Vec::new());
        world.complete_research(PlayerId(0), crate::Tech::CastleAge, &mut Vec::new());
        if let Some(player) = world.economy.players.get_mut(&PlayerId(0)) {
            player.stockpile = Stockpile {
                food: 10_000,
                wood: 10_000,
                gold: 10_000,
                stone: 10_000,
            };
        }
        world.insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(98, 124, 4, 4),
            true,
        )?;
        for n in 0..4 {
            for (kind, x) in [(UnitKind::Militia, 112), (UnitKind::Archer, 106)] {
                world.spawn_kind(
                    PlayerId(0),
                    kind,
                    aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, 130 + n * 2))
                        .map_err(|_| EconomyError::InvalidFootprint)?,
                )?;
            }
        }
        for (kind, x, y) in [
            (UnitKind::BatteringRam, 102, 132),
            (UnitKind::Knight, 110, 125),
            (UnitKind::Knight, 110, 141),
            (UnitKind::Scout, 118, 130),
            (UnitKind::Scout, 118, 134),
        ] {
            world.spawn_kind(
                PlayerId(0),
                kind,
                aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, y))
                    .map_err(|_| EconomyError::InvalidFootprint)?,
            )?;
        }
        for n in 0..5 {
            let id = world.spawn_kind(
                PlayerId(1),
                UnitKind::Militia,
                aoe_core::WorldPosition::from_tile_center(TileCoord::new(166, 128 + n * 2))
                    .map_err(|_| EconomyError::InvalidFootprint)?,
            )?;
            world.issue_stance(PlayerId(1), &[id], aoe_core::CombatStance::StandGround)?;
        }
        Ok((world, primary))
    }

    /// Three armies within sight of their Castle, ready for a campaign.
    pub fn general_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        use crate::UnitKind;
        let (mut world, _) = Self::army_demo(seed, true)?;
        let player = PlayerId(0);
        let at = |x, y| super::placement::position(TileCoord::new(x, y));
        world.spawn_kind(player, UnitKind::Captain, at(108, 128)?)?;
        for (y, kind) in [(118, UnitKind::Archer), (142, UnitKind::Knight)] {
            for n in 0..6 {
                world.spawn_kind(player, kind, at(109 + n, y)?)?;
            }
            world.spawn_kind(player, UnitKind::Captain, at(108, y)?)?;
        }
        let general = world.spawn_kind(player, UnitKind::General, at(105, 128)?)?;
        world.set_fog_disabled(true);
        Ok((world, general))
    }

    /// Local Town Center economy fixture; production, garrison and management use
    /// exactly the same orders as a match. The existing demo clock runs 4x.
    pub fn steward_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let (mut world, primary) = Self::military_demo(seed)?;
        // Keep dev's training fixture wolf-free, including retained corpses.
        world.remove_animals_matching(crate::AnimalKind::is_predator);
        world.isolate_economy_demo(primary);
        world.complete_research(PlayerId(0), crate::Tech::CastleAge, &mut Vec::new());
        world.insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            TileRect::from_xywh(139, 134, 4, 4),
            true,
        )?;
        Ok((world, primary))
    }

    /// Territory showcase on the four-times clock: two overlapping Town Centers, 40
    /// busy farmers between them and both Stewards waiting outside. Garrisoning
    /// the first adopts every farmer; garrisoning the second splits the area.
    /// All orders stay real.
    pub fn steward_territory_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        use crate::UnitKind;
        let (mut world, primary) = Self::military_demo(seed)?;
        world.set_fog_disabled(true);
        // The inherited military scene contains opponents. This comparison
        // isolates management while the owner activates both Town Centers.
        world.isolate_economy_demo(primary);
        world.complete_research(PlayerId(0), crate::Tech::CastleAge, &mut Vec::new());
        for (x, y) in [(100, 100), (150, 100)] {
            let footprint = TileRect::from_xywh(x, y, 4, 4);
            world.insert_building(PlayerId(0), BuildingKind::TownCenter, footprint, true)?;
            let at = aoe_core::WorldPosition::from_tile_center(TileCoord::new(x + 2, y + 5))
                .map_err(|_| EconomyError::InvalidFootprint)?;
            world.spawn_kind(PlayerId(0), UnitKind::Steward, at)?;
        }
        for i in 0..40 {
            let at = TileCoord::new(87 + 5 * (i % 16), 146 + 5 * (i / 16));
            let farm = world.insert_building(
                PlayerId(0),
                BuildingKind::Farm,
                TileRect::from_xywh(at.x, at.y, 5, 5),
                true,
            )?;
            let worker = world.spawn_villager(
                PlayerId(0),
                aoe_core::WorldPosition::from_tile_center(TileCoord::new(at.x + 3, at.y))
                    .map_err(|_| EconomyError::InvalidFootprint)?,
            )?;
            world.issue_farm(PlayerId(0), worker, farm)?;
        }
        Ok((world, primary))
    }

    /// Farmland-only comparison: 24 idle workers, one Mill and prepaid wood.
    /// The accelerated clock keeps ordinary farm construction filmable.
    pub fn steward_farming_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        use crate::UnitKind;
        use aoe_core::WorldPosition;
        let mut config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        config.tick_hz = 1;
        let mut world = Self::new(config)?;
        world.set_fog_disabled(true);
        let position = |x, y| {
            WorldPosition::from_tile_center(TileCoord::new(x, y))
                .map_err(|_| EconomyError::InvalidFootprint)
        };
        let primary = world.spawn_kind(PlayerId(0), UnitKind::Scout, position(135, 135)?)?;
        let footprint = TileRect::from_xywh(100, 100, 4, 4);
        let castle =
            world.insert_building(PlayerId(0), BuildingKind::TownCenter, footprint, true)?;
        world.insert_building(
            PlayerId(0),
            BuildingKind::Mill,
            TileRect::from_xywh(115, 115, 2, 2),
            true,
        )?;
        for n in 0..10 {
            world.insert_building(
                PlayerId(0),
                BuildingKind::House,
                TileRect::from_xywh(10 + n * 3, 10, 2, 2),
                true,
            )?;
        }
        world.complete_research(PlayerId(0), crate::Tech::FeudalAge, &mut Vec::new());
        world.complete_research(PlayerId(0), crate::Tech::CastleAge, &mut Vec::new());
        if let Some(player) = world.economy.players.get_mut(&PlayerId(0)) {
            player.stockpile = Stockpile {
                food: 10_000,
                wood: 50_000,
                gold: 10_000,
                stone: 10_000,
            };
        }
        let steward = world.spawn_kind(PlayerId(0), UnitKind::Steward, position(99, 100)?)?;

        for n in 0..24 {
            world.spawn_villager(PlayerId(0), position(122 + (n % 8) * 2, 123 + (n / 8) * 2)?)?;
        }
        world.issue_garrison(PlayerId(0), steward, castle)?;
        Ok((world, primary))
    }

    /// Four-times-clock military playground; commands remain authoritative.
    pub fn military_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let mut config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        config.tick_hz = 5;
        let mut world = Self::new(config)?;
        let primary = world.initialize_village(PlayerId(0), TileCoord::new(128, 128))?;
        if let Some(p) = world.economy.players.get_mut(&PlayerId(0)) {
            p.stockpile = Stockpile {
                food: 10000,
                wood: 10000,
                gold: 10000,
                stone: 10000,
            };
        }
        world.complete_research(PlayerId(0), crate::Tech::FeudalAge, &mut Vec::new());
        for (kind, x, y) in [
            (BuildingKind::Barracks, 121, 130),
            (BuildingKind::ArcheryRange, 128, 122),
            (BuildingKind::Stable, 131, 124),
            (BuildingKind::Blacksmith, 124, 126),
            (BuildingKind::House, 123, 135),
            (BuildingKind::House, 120, 135),
        ] {
            let r = kind.rules();
            world.insert_building(
                PlayerId(0),
                kind,
                TileRect::new(
                    TileCoord::new(x, y),
                    TileCoord::new(x + r.side, y + r.depth),
                ),
                true,
            )?;
        }
        for (kind, x, y) in [
            (crate::UnitKind::Militia, 126, 136),
            (crate::UnitKind::Scout, 128, 137),
        ] {
            world.spawn_kind(
                PlayerId(1),
                kind,
                aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, y))
                    .map_err(|_| EconomyError::InvalidFootprint)?,
            )?;
        }
        Ok((world, primary))
    }

    /// A supplied company and buildings past their free hour exhaust a small
    /// reserve of food and wood in a few seconds of play.
    pub fn food_upkeep_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let (mut world, primary) = Self::military_demo(seed)?;
        world.isolate_economy_demo(primary);
        let owner = PlayerId(0);
        let state = world
            .economy
            .players
            .get_mut(&owner)
            .ok_or(EconomyError::NotOwner)?;
        state.stockpile.food = 12;
        state.stockpile.wood = crate::WOOD_UPKEEP_LEAVES + 1;
        let old: Vec<EntityId> = world.economy.buildings.keys().copied().collect();
        for id in old {
            world.upkeep_starts_at(id, 0);
        }
        for row in 0..5 {
            for col in 0..6 {
                let position =
                    aoe_core::WorldPosition::from_tile_center(TileCoord::new(126 + col, 134 + row))
                        .map_err(|_| EconomyError::InvalidFootprint)?;
                world.spawn_kind(owner, crate::UnitKind::Militia, position)?;
            }
        }
        Ok((world, primary))
    }

    pub fn feudal_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let mut config =
            WorldConfig::new(256, 256, seed).map_err(|_| EconomyError::InvalidFootprint)?;
        config.tick_hz = 1;
        let mut world = Self::new(config)?;
        let primary = world.initialize_village(PlayerId(0), TileCoord::new(128, 128))?;
        if let Some(player) = world.economy.players.get_mut(&PlayerId(0)) {
            player.stockpile = Stockpile {
                food: 120_000,
                wood: 10_000,
                gold: 10_000,
                stone: 10_000,
            };
        }
        for (kind, x, y) in [
            (BuildingKind::LumberCamp, 134, 128),
            (BuildingKind::Mill, 128, 136),
            (BuildingKind::Barracks, 120, 128),
        ] {
            let r = kind.rules();
            let rect = TileRect::new(
                TileCoord::new(x, y),
                TileCoord::new(x + r.side, y + r.depth),
            );
            world.validate_footprint(PlayerId(0), rect)?;
            world.insert_building(PlayerId(0), kind, rect, true)?;
        }
        Ok((world, primary))
    }
}
