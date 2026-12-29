use super::*;

#[test]
fn rally_to_an_exhausted_node_assigns_new_villagers_the_nearest_same_kind() {
    for kind in [ResourceKind::Wood, ResourceKind::Food, ResourceKind::Stone] {
        let (package, pages, water) = fixture::flat_fixture(false);
        let mut world =
            GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
        world
            .initialize_village(PlayerId(0), TileCoord::new(64, 64))
            .unwrap();
        let center = world.buildings().next().unwrap().id;
        let old = world
            .starting_resources()
            .into_iter()
            .find(|n| n.kind == kind)
            .unwrap();
        world.set_fog_disabled(true);
        world
            .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Resource(old.id))
            .unwrap();
        let Terrain::Map { generator, overlay } = &mut world.terrain else {
            unreachable!()
        };
        overlay
            .deplete(generator, old.id, old.initial_amount)
            .unwrap();
        let next = world
            .nearest_resource(old.tile, kind, 10, Some(old.id))
            .unwrap();
        world
            .issue_train(PlayerId(0), center, UnitKind::Villager)
            .unwrap();
        advance(&mut world, 500);
        let trained = world.units().max_by_key(|u| u.id).unwrap().id;
        assert_eq!(world.gather_target(trained), Some(next.id), "{kind:?}");
        advance(&mut world, 1000);
        assert!(
            world.resource_remaining(next.id).unwrap() < next.initial_amount,
            "{kind:?}"
        );
    }
}

mod army;
mod camp_rally;
mod exits;
mod farm_rally;
mod farm_shelter;
mod housing_cap;
mod mixed;
mod population;
mod queues;
pub(super) mod spent_rally;
mod timers;

impl GameWorld {
    pub(in crate::game_world::tests) fn assert_queued_population(&self) {
        let mut counted = std::collections::BTreeMap::new();
        for building in self.economy.buildings.values() {
            let units = building.queued_units().count();
            if units > 0 {
                *counted.entry(building.player).or_insert(0_usize) += units;
            }
        }
        assert_eq!(self.economy.queued_units, counted);
    }
}

#[test]
fn conquest_cancels_the_losing_queue_and_preserves_the_winners() {
    let (mut world, _, center) = village();
    let (loser, winner) = (PlayerId(0), PlayerId(1));
    world
        .initialize_village(winner, TileCoord::new(192, 192))
        .unwrap();
    let other = world
        .player_buildings_of(winner, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    for (owner, site) in [(loser, center), (winner, other)] {
        world.issue_train(owner, site, UnitKind::Villager).unwrap();
    }
    world.assert_queued_population();
    world.transfer_conquered_buildings(loser, winner);
    world.assert_queued_population();
    assert_eq!(world.building(center).unwrap().player, winner);
    assert!(world.building(center).unwrap().production_queue.is_empty());
    assert_eq!(world.economy.queued_units[&winner], 1);
    assert!(!world.economy.queued_units.contains_key(&loser));
}
