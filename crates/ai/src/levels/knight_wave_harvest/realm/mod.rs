//! The realm: the Steward's weights, the straight road to the Castle Age, Town Centers, Stables,
//! research and Knights.
mod army;
mod build;
mod construction;
mod crews;
mod expansion;
mod growth;
mod hands;
mod hunting;
mod safety;
mod steward;
mod study;
mod trade;

use super::{Ai, Turn, near};
use aoe_sdk::{
    Age, Building, BuildingKind, Economy, EntityId, Tech, TileCoord, Unit, UnitKind,
    distance_squared,
};
use std::collections::BTreeSet;

/// The realm as one decision sees it.
struct Town<'a> {
    home: TileCoord,
    buildings: &'a [Building],
    villagers: &'a [Unit],
    count: usize,
    soldiers: usize,
    dark: bool,
    castle: bool,
    advancing: bool,
    farmless: bool,
    alarm: usize,
    enemy_side: Option<TileCoord>,
    secure: bool,
    riders: bool,
    school: BuildingKind,
}

impl Town<'_> {
    fn total(&self, kind: BuildingKind) -> usize {
        self.buildings.iter().filter(|b| b.kind() == kind).count()
    }

    fn done(&self, kind: BuildingKind) -> usize {
        self.buildings
            .iter()
            .filter(|b| b.kind() == kind && b.complete())
            .count()
    }

    fn studying(&self, tech: Tech) -> bool {
        self.buildings
            .iter()
            .any(|b| b.state.queued_technologies().any(|t| t == tech))
    }
}

impl Ai {
    pub(super) fn run_realm(&mut self, turn: &mut Turn<'_>, eco: &Economy) {
        let world = turn.world;
        let Some(home) = self.home else { return };
        let buildings = world.my_buildings(None);
        let villagers = world.my_units(Some(UnitKind::Villager));
        let hidden: usize = buildings
            .iter()
            .flat_map(|b| b.garrison())
            .filter(|g| g.kind == UnitKind::Villager)
            .count();
        let count = villagers.len() + hidden;
        let soldiers = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military())
            .count();
        let studying = |tech: Tech| {
            buildings
                .iter()
                .any(|b| b.state.queued_technologies().any(|t| t == tech))
        };
        let dark = eco.age() == Age::Dark;
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        let advancing = studying(Tech::FeudalAge) || studying(Tech::CastleAge);
        let done = |kind: BuildingKind| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && b.complete())
                .count()
        };
        // A realm without Knights masses Archers from Ranges instead.
        let riders = *self.riders.get_or_insert_with(|| {
            world.civilisation().is_none_or(|c| {
                c.training_options(BuildingKind::Stable, Age::Castle, &[])
                    .contains(&UnitKind::Knight)
            })
        });
        let school = if riders {
            BuildingKind::Stable
        } else {
            BuildingKind::ArcheryRange
        };
        let mut busy: BTreeSet<EntityId> = BTreeSet::new();

        self.shelter(turn, home, &buildings);
        self.wildlife_guard(turn, &villagers, &mut busy);
        self.stage_hunt(turn, eco, home, &villagers, &mut busy);
        let threats = world.visible_enemies();
        let alarm = threats
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), home, 38))
            .count();
        let enemy_side = threats
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), home, 38))
            .min_by_key(|e| (distance_squared(home, e.tile()), e.id()))
            .map(Unit::tile);
        self.evacuate(turn, home, &villagers, &buildings, &threats, &mut busy);
        let farmless = world
            .civilisation()
            .is_some_and(|c| !c.building_available(BuildingKind::Farm));
        let established = done(BuildingKind::Market) > 0 && done(BuildingKind::Blacksmith) > 0;
        let bow_screen = done(BuildingKind::ArcheryRange) > 0 && soldiers >= 5;
        let secure = castle
            || bow_screen
            || (established && count >= 29 && (alarm < 3 || turn.bank.food >= 950));

        let town = Town {
            home,
            buildings: &buildings,
            villagers: &villagers,
            count,
            soldiers,
            dark,
            castle,
            advancing,
            farmless,
            alarm,
            enemy_side,
            secure,
            riders,
            school,
        };
        let (saving, feudal_ready) = self.grow(turn, eco, &town);
        self.raise_buildings(turn, eco, &town, feudal_ready, &mut busy);
        self.sow_fields(turn, eco, &town, saving, &mut busy);
        self.expand(turn, eco, &town, &mut busy);

        if !dark {
            let standing = study::Standing {
                count,
                soldiers,
                riders,
                saving,
            };
            self.study(turn, eco, &buildings, standing);
        }
        self.train(turn, eco, &buildings, soldiers, count, school);
        self.crews(turn, eco, &villagers, &buildings, &mut busy);
        self.hands(turn, home, &villagers, &buildings, dark, &mut busy);
    }
}
