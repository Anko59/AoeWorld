//! Steel and arrows, and the rams that open the forts.
use super::super::{Ai, Ask, Turn, table};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, Tech, UnitKind as U,
    distance_squared, rules,
};
use std::collections::BTreeSet;

/// Steel in the order it is wanted: fewest Villagers, fewest soldiers, and whether its price is
/// put aside when it cannot be paid at once. Axes and barrows are bought in purse.rs.
const STEEL: [(Tech, usize, usize, bool); 8] = [
    (Tech::ManAtArms, 0, 3, true),
    (Tech::LongSwordsman, 0, 8, true),
    (Tech::ScaleMailArmor, 24, 8, false),
    (Tech::Forging, 26, 8, false),
    (Tech::TwoHandedSwordsman, 0, 15, true),
    (Tech::Champion, 0, 30, true),
    (Tech::Arson, 34, 14, false),
    (Tech::ChainMailArmor, 40, 16, true),
];

/// What makes a bow a weapon, by the number of bows that carry it.
const ARROWS: [(Tech, usize, bool); 11] = [
    (Tech::Fletching, 5, false),
    (Tech::Crossbowman, 5, true),
    (Tech::BodkinArrow, 10, true),
    (Tech::Arbalester, 12, true),
    (Tech::Bracer, 20, false),
    (Tech::EliteSkirmisher, 12, false),
    (Tech::ThumbRing, 24, false),
    (Tech::HeavyCavalryArcher, 24, false),
    (Tech::PaddedArcherArmor, 20, false),
    (Tech::LeatherArcherArmor, 32, false),
    (Tech::Ballistics, 36, false),
];

const REST: [(Tech, usize, usize, bool); 19] = [
    (Tech::Squires, 40, 16, false),
    // Outriders are the smaller part of the army: their steel waits for that of the swords.
    (Tech::LightCavalry, 90, 60, false),
    (Tech::Bloodlines, 100, 70, false),
    (Tech::Hussar, 140, 100, false),
    (Tech::IronCasting, 45, 20, true),
    (Tech::Gambesons, 45, 20, false),
    (Tech::Pikeman, 45, 25, false),
    (Tech::PlateMailArmor, 0, 40, true),
    (Tech::BlastFurnace, 0, 40, true),
    (Tech::CappedRam, 60, 40, false),
    (Tech::Conscription, 100, 60, false),
    (Tech::Halberdier, 100, 80, false),
    (Tech::SiegeRam, 100, 80, false),
    (Tech::Masonry, 120, 80, false),
    // Arrows of the roofs too.
    (Tech::Fletching, 90, 60, false),
    (Tech::BodkinArrow, 110, 80, false),
    (Tech::MurderHoles, 130, 90, false),
    (Tech::Guilds, 120, 80, false),
    (Tech::Hoardings, 150, 120, false),
];

impl Ai {
    /// What our people breaks forts with.
    pub(super) fn ram_kind(&self, turn: &Turn<'_>, eco: &Economy) -> Option<U> {
        let known: Vec<Tech> = eco.researched().collect();
        let siege = match turn.world.civilisation() {
            Some(c) => c.training_options(B::SiegeWorkshop, eco.age(), &known),
            None => rules::training_options(B::SiegeWorkshop, eco.age(), &known),
        };
        siege
            .iter()
            .find(|k| rules::unit_profile(**k).line == U::BatteringRam)
            .or_else(|| siege.iter().find(|k| rules::unit_profile(**k).range <= 2))
            .copied()
    }

    /// The rams of the hosts are paid before recruits, fields and camps: at the end of the line
    /// they rarely find their price, and nothing else breaks a fort.
    pub(super) fn open_forts(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        soldiers: usize,
    ) {
        let Some(shop) = buildings
            .iter()
            .filter(|b| {
                b.kind() == B::SiegeWorkshop && b.complete() && b.state.production_queue.is_empty()
            })
            .min_by_key(|b| {
                let far = self
                    .war
                    .spearhead(20)
                    .map_or(0, |f| distance_squared(b.center(), f));
                (far, b.id())
            })
        else {
            return;
        };
        let Some(kind) = self.ram_kind(turn, eco) else {
            return;
        };
        let mut rams = 0;
        for k in self
            .men
            .clone()
            .into_iter()
            .chain(buildings.iter().flat_map(|b| b.state.queued_units()))
        {
            rams += usize::from(self.profile(k).siege);
        }
        if rams >= (soldiers / 40 + 2).min(8) {
            return;
        }
        let price = turn.unit_cost(kind);
        if turn.pay(price) {
            let order = Order::Train {
                building: shop.id(),
                kind,
            };
            self.send(turn, order, Ask::Other("first ram"));
        } else {
            turn.save(price);
        }
    }

    pub(super) fn study(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        count: usize,
        soldiers: usize,
    ) {
        if eco.age() == Age::Dark {
            return;
        }
        // A price is put aside only when a minute of harvest brings it, and two at most.
        let (stock, flow) = (eco.stockpile(), eco.state.recent_deliveries);
        let mut held = 0;
        let mut used: BTreeSet<EntityId> = BTreeSet::new();
        // Riders in sight: the pike comes before all other steel, and its price is put aside.
        let cavalry = self.foes_seen().0 >= 8;
        let bows = self.archers;
        let pikes = [
            (Tech::Pikeman, 0, 10, true),
            (Tech::Halberdier, 0, 30, true),
        ];
        let first = pikes.into_iter().filter(|_| cavalry);
        let arrows = ARROWS
            .into_iter()
            .filter(|(_, own, _)| bows >= *own)
            .map(|(tech, _, hold)| (tech, 0, 16, hold));
        let mut met: BTreeSet<u8> = BTreeSet::new();
        for (tech, villagers, army, hold) in first.chain(STEEL).chain(arrows).chain(REST) {
            if !met.insert(tech as u8)
                || count < villagers
                || soldiers < army
                || eco.has_researched(tech)
                || self.bad_techs.contains_key(&(tech as u8))
                || buildings
                    .iter()
                    .any(|b| b.state.queued_technologies().any(|t| t == tech))
                || self.lacks(turn, tech)
            {
                continue;
            }
            let Some(row) = table().iter().find(|r| r.tech == tech) else {
                continue;
            };
            if row.age > eco.age() || row.prerequisite.is_some_and(|p| !eco.has_researched(p)) {
                continue;
            }
            let Some(place) = buildings
                .iter()
                .filter(|b| b.kind() == row.building && b.complete() && !used.contains(&b.id()))
                .min_by_key(|b| (b.state.production_queue.len(), b.id()))
            else {
                continue;
            };
            if place.state.production_queue.len() > 2 {
                continue;
            }
            let cost = turn.tech_cost(tech);
            if turn.pay(cost) {
                used.insert(place.id());
                let order = Order::Research {
                    building: place.id(),
                    tech,
                };
                self.send(turn, order, Ask::Study(tech));
            } else if hold
                && held < 2
                && u64::from(cost.food) <= u64::from(stock.food) + flow[0]
                && u64::from(cost.gold) <= u64::from(stock.gold) + flow[2]
                && u64::from(cost.wood) <= u64::from(stock.wood) + flow[1]
            {
                held += 1;
                turn.save(cost);
            }
        }
    }

    pub fn lacks(&self, turn: &Turn<'_>, tech: Tech) -> bool {
        turn.world
            .civilisation()
            .is_some_and(|c| !c.technologies().iter().any(|row| row.tech == tech))
    }
}
