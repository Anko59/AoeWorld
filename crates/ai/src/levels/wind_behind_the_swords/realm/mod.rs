//! The realm: Stewards, Town Centers, ages, buildings, research and the training of the army.
//! Barracks, Blacksmith and Market carry the town to the Castle Age; then Ranges put a wing of
//! bows behind the swords, as large as the enemies seen deserve.
mod arms;
mod expand;
mod footing;
mod needs;
mod owed;
mod stewards;
mod trade;
mod train;

use super::{Ai, Census, Known, Turn, Works, near, table, toward};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Tech, TileCoord, Unit, UnitKind as U,
    distance_squared,
};
use std::collections::BTreeSet;

const FEUDAL_AT: usize = 18;
const CASTLE_AT: usize = 26;

/// Every Town Center feeds Villagers for itself, without an end.
fn crowd(towns: usize) -> usize {
    (200 + 60 * towns.saturating_sub(3)).min(440)
}

/// What the first part of a realm decision tells the later ones.
struct Footing {
    saving: bool,
    next_age: Option<(Tech, f64)>,
    bare: bool,
    army_owed: bool,
    emergency: bool,
    alarm: usize,
    threat: bool,
    defend: bool,
    clicked: bool,
    steel: bool,
}

/// What the Market's orders depend on.
struct Dealing {
    saving: bool,
    farmless: bool,
    towns: usize,
    forting: bool,
}

impl Census<'_> {
    fn total(&self, kind: B) -> usize {
        self.buildings.iter().filter(|b| b.kind() == kind).count()
    }

    fn done(&self, kind: B) -> usize {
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

    /// Whether the buildings an age asks for stand.
    fn ready(&self, tech: Tech) -> bool {
        table()
            .iter()
            .find(|row| row.tech == tech)
            .is_some_and(|row| {
                row.building_kinds
                    .iter()
                    .filter(|k| self.done(**k) > 0)
                    .count()
                    >= row.building_count
            })
    }
}

impl Ai {
    pub fn run_realm(&mut self, turn: &mut Turn<'_>, eco: &Economy) {
        let world = turn.world;
        let Some(home) = self.home else { return };
        let buildings = world.my_buildings(None);
        let villagers = world.my_units(Some(U::Villager));
        let hidden = buildings
            .iter()
            .flat_map(|b| b.garrison())
            .filter(|g| g.kind == U::Villager)
            .count();
        let count = villagers.len() + hidden;
        // Only the scout himself is no soldier: some peoples start with a man of the same kind as
        // their foot, and sixty of them once counted as none.
        self.men = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && u.kind() != U::Scout && Some(u.id()) != self.war.spy)
            .map(Unit::kind)
            .collect();
        self.archers = 0;
        for kind in self.men.clone() {
            let p = self.profile(kind);
            self.archers += usize::from(p.ranged && !p.siege && !p.naval);
        }
        let soldiers = self.men.len();
        self.plots = buildings.iter().map(Building::footprint).collect();
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let can = |kind: B| {
            world
                .civilisation()
                .is_none_or(|c| c.building_available(kind))
        };
        let stock = eco.stockpile();
        let farmless = !can(B::Farm);
        let mut busy: BTreeSet<EntityId> = BTreeSet::new();
        let census = Census {
            home,
            count,
            soldiers,
            villagers: &villagers,
            buildings: &buildings,
        };
        let total = |kind: B| census.total(kind);
        let done = |kind: B| census.done(kind);

        // --- The pulse: what really arrived in the last minute.
        let [fed, logs] = [0, 1].map(|i| eco.state.recent_deliveries[i] as usize);
        let clock = world.seconds();
        self.starving = clock > 170 && stock.food < 120 && fed < 8 + count;
        self.lean = clock > 150 && stock.food < 150 && fed < count * 14;
        self.woodless = count >= 14 && clock > 480 && stock.wood < 130 && logs * 2 < count * 3;
        // On a treeless plain (Syrian edge, 20 realms) the four who founded a Market by minute 14
        // took the first four places; the others sat for an hour on 15,000 gold and ten planks.
        self.tight =
            can(B::Market) && total(B::Market) == 0 && clock > 240 && self.start.wood < 1300;
        if castle && count >= 45 && self.due("timber", turn.now, 40 * turn.hz) {
            self.timber = self.has_forest(turn, home, count, &buildings);
        }
        self.dry = done(B::Market) > 0
            && self.start.wood < 700
            && logs < count * 2
            && !(castle && count >= 45 && self.timber);
        // A hungry army strikes at half speed and nobody new is trained.
        turn.bank.food = turn
            .bank
            .food
            .saturating_sub((soldiers as u32 * 2).min(300));

        let ageing = census.studying(Tech::FeudalAge) || census.studying(Tech::CastleAge);
        self.survey(turn, home, count, ageing);
        self.shelter(turn, home, &buildings);
        self.refuge(turn, home, &villagers, &buildings, &mut busy);
        self.wildlife_guard(turn, &villagers, &mut busy);
        // The first hundred stone is the second Town Center's: before it stands a tower is only for
        // a town that is really bleeding.
        let two = total(B::TownCenter) >= 2 || eco.age() == Age::Imperial;
        if !dark && (two || self.worker_losses.len() >= 4 || stock.stone >= 325) {
            self.towers(turn, home, stock.stone, &villagers, &buildings, &mut busy);
        }
        // An ordinary start goes straight to the Castle Age; the odd ones have their own cures.
        if !castle && !self.tight && !self.dry && !farmless && !self.boxed && clock < 2700 {
            self.run_boom(turn, eco, census, &mut busy);
            return;
        }

        let footing = self.war_footing(turn, eco, census, &mut busy);
        self.town_needs(turn, eco, census, &footing, &mut busy);
        let sowing = self.owed_next(turn, eco, census, &footing, &mut busy);
        self.expand(turn, eco, census, &footing, sowing, &mut busy);
    }

    /// The side of the town that looks at the enemy: Barracks stand there.
    pub(super) fn gate(&self, home: TileCoord) -> TileCoord {
        self.known
            .values()
            .map(Known::center)
            .min_by_key(|k| (distance_squared(*k, home), *k))
            .map_or(home, |foe| toward(home, foe, 10))
    }

    /// A Castle beside each town, on the enemy's side.
    fn forts(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        count: usize,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let castles: Vec<&Building> = buildings.iter().filter(|b| b.kind() == B::Castle).collect();
        let towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .map(Building::center)
            .collect();
        if count < 46
            || castles.len() >= towns.len().max(1)
            || castles.iter().any(|b| !b.complete())
            || !turn.has(turn.building_cost(B::Castle))
        {
            return;
        }
        let town = towns
            .iter()
            .find(|t| !castles.iter().any(|b| near(b.center(), **t, 16)))
            .copied()
            .unwrap_or(home);
        let foe = self
            .known
            .values()
            .map(Known::center)
            .min_by_key(|k| (distance_squared(*k, town), *k));
        let at = foe.map_or(town, |f| toward(town, f, 8));
        self.build(
            turn,
            Works {
                kind: B::Castle,
                at,
                radius: 12,
                hands: 8,
            },
            villagers,
            busy,
        );
    }
}
