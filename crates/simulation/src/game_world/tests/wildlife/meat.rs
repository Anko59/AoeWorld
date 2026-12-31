//! Every species that gives food is worked to the last of it.
use super::*;

#[test]
fn every_food_species_is_killed_beside_a_town_center_and_eaten_to_the_end() {
    for kind in AnimalKind::ALL.into_iter().filter(|k| k.rules().food != 0) {
        let mut w = world();
        w.set_fog_disabled(true);
        w.place_town_center(PlayerId(0), TileCoord::new(95, 95))
            .unwrap();
        // Enough hands to outlast the animal's blows.
        let hands: Vec<_> = (0..6)
            .map(|n| w.spawn_villager(PlayerId(0), at(101, 97 + n)).unwrap())
            .collect();
        let animal = w.spawn_animal(kind, at(104, 100)).unwrap();
        w.advance();
        w.issue_hunt(PlayerId(0), &hands, animal).unwrap();
        let food = u64::from(kind.rules().food);
        let mut ticks = 0;
        // Meat rots while nobody works it, so a little less than all arrives.
        while w.animal(animal).is_some_and(|a| a.food_remaining > 0) && ticks < 20 * 900 {
            w.advance();
            ticks += 1;
        }
        run(&mut w, 20 * 60);
        let stored = u64::from(w.player_economy(PlayerId(0)).unwrap().stockpile.food);
        let carried: u64 = hands
            .iter()
            .filter_map(|&id| w.unit(id)?.carried)
            .map(|load| u64::from(load.amount))
            .sum();
        assert!(
            w.animal(animal).is_none_or(|a| a.food_remaining == 0),
            "{kind:?} left {:?}",
            w.animal(animal)
        );
        assert!(
            stored + carried > food * 3 / 4,
            "{kind:?}: {stored} stored of {food}"
        );
    }
}
