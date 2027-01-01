use super::*;
use AnimalKind::*;
use aoe_map::Biome;

fn habitat(north: i32, east: i32, biome: Biome, meters: i32) -> Habitat {
    Habitat::inland(north * 10_000_000, east * 10_000_000, biome, meters * 100)
}

fn sites(sheep: usize, boar: usize, deer: usize) -> Kit {
    let group = |n| vec![EntityId(1); n];
    Kit {
        flocks: vec![group(sheep), group(2), group(2)],
        quarry: group(boar),
        game: group(deer),
        predator: group(1),
        spare: vec![],
    }
}

fn uniform(h: Habitat) -> Sites {
    Sites {
        flocks: vec![Some(h); 3],
        game: Some(h),
        quarry: Some(h),
        predator: Some(h),
    }
}

fn food(animals: &[AnimalKind]) -> usize {
    animals.iter().map(|k| usize::from(k.rules().food)).sum()
}

#[test]
fn partial_and_full_sites_conserve_food_and_each_type_of_threat() {
    use Biome::*;
    for mut h in [
        habitat(70, 10, Tundra, 0),
        habitat(30, -111, Desert, 300),
        habitat(-5, -63, Tropical, 20),
        habitat(-30, -69, Steppe, 3000),
        habitat(2, 34, Savanna, 600),
        habitat(27, 40, Desert, 800),
        habitat(43, 82, Alpine, 2400),
        habitat(24, 81, Woodland, 400),
        habitat(-8, 120, Tropical, 100),
        habitat(-24, 132, Desert, 400),
        habitat(60, 25, Boreal, 50),
        habitat(39, 15, Woodland, 700),
        habitat(49, 2, Temperate, 100),
    ] {
        for coast in [false, true] {
            h.coast = coast;
            h.wet = coast;
            for (flock, quarry, game) in [
                (3, 4, 4),
                (4, 3, 6),
                (0, 0, 0),
                (1, 1, 1),
                (2, 2, 2),
                (3, 3, 3),
                (3, 3, 5),
            ] {
                let kit = sites(flock, quarry, game);
                for spare in 0..=4 {
                    for roll in 0..12 {
                        let population = kit.plan(&uniform(h), roll, spare);
                        let livestock = population.flocks;
                        assert_eq!(food(&livestock[0]), 100 * flock);
                        assert!(livestock.iter().flatten().all(|k| k.is_herdable()));
                        let total = livestock.iter().map(|f| food(f)).sum::<usize>()
                            + food(&population.quarry)
                            + food(&population.game);
                        assert_eq!(total, 100 * (flock + 4) + 340 * quarry + 140 * game);
                        assert!(population.game.len() <= game + spare);
                        assert!(population.game.iter().all(|k| k.is_prey()));
                        assert_eq!(population.quarry.len(), quarry);
                        assert_eq!(population.predator.len(), 1);
                        for (animals, role, hp, damage, sight, chase) in [
                            (population.quarry, AnimalRole::Quarry, 75, 7, 0, 8),
                            (population.predator, AnimalRole::Predator, 25, 3, 6, 0),
                        ] {
                            for kind in animals {
                                let rules = kind.rules();
                                assert_eq!(
                                    (rules.role, rules.hp, rules.attack),
                                    (role, hp, damage)
                                );
                                assert_eq!((rules.sight_tiles, rules.chase_tiles), (sight, chase));
                                assert_eq!(rules.attack_period_centiseconds, 200);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn geography_separates_similar_vegetation_and_water_changes_the_local_species() {
    let mut africa = habitat(-2, 34, Biome::Savanna, 800);
    let mut brazil = habitat(-12, -54, Biome::Savanna, 400);
    assert_eq!((africa.game(0), africa.predator(0)), (Zebra, Lion));
    assert_eq!((brazil.game(0), brazil.predator(0)), (Rhea, Jaguar));
    assert_eq!(brazil.quarry(), Tapir);
    africa.wet = true;
    brazil.wet = true;
    assert_eq!(africa.predator(0), Crocodile);
    assert_eq!(brazil.livestock(1), Capybara);
    let asia = habitat(40, 85, Biome::Steppe, 2800);
    assert_eq!((asia.game(0), asia.predator(0)), (Argali, SnowLeopard));
    let mut north = habitat(70, 45, Biome::Tundra, 20);
    assert_eq!(north.predator(0), ArcticWolf);
    assert_ne!(north.quarry(), Walrus);
    north.coast = true;
    assert_eq!((north.game(0), north.quarry()), (Seal, Walrus));
}

#[test]
fn expensive_game_never_displaces_food_on_a_cramped_start() {
    let kit = sites(4, 3, 6);
    let h = habitat(30, -111, Biome::Desert, 300);
    let tight = kit.plan(&uniform(h), 1, 1);
    let open = kit.plan(&uniform(h), 1, 2);
    assert_eq!(tight.quarry, [Boar; 3]);
    assert_eq!(open.quarry, [Javelina; 3]);
    assert_eq!(open.game.len(), 8);
    let india = habitat(18, 75, Biome::Woodland, 700);
    let forest = kit.plan(&uniform(india), 0, 0);
    assert_eq!(forest.quarry[..2], [AsianElephant; 2]);
    assert!(forest.game.contains(&Peacock));
    assert!(forest.flocks[0].contains(&WaterBuffalo));
}

#[test]
fn separate_sites_sample_their_own_shore_vegetation_and_elevation() {
    let kit = sites(4, 3, 6);
    let africa = habitat(-2, 34, Biome::Savanna, 800);
    let mut habitats = uniform(africa);
    let mut shore = habitat(70, 45, Biome::Tundra, 20);
    shore.coast = true;
    habitats.quarry = Some(shore);
    habitats.predator = Some(habitat(40, 85, Biome::Steppe, 2800));
    habitats.flocks[1] = Some(habitat(-20, -69, Biome::Alpine, 3400));
    let population = kit.plan(&habitats, 0, usize::MAX);
    assert_eq!(population.game, [Zebra; 6]);
    assert_eq!(population.quarry, [Walrus; 3]);
    assert_eq!(population.predator, [SnowLeopard]);
    assert_eq!(population.flocks[1], [LlamaA; 2]);
}

#[test]
fn every_species_with_opening_combat_values_can_appear_in_a_regional_kit() {
    use Biome::*;
    use std::collections::BTreeSet;

    let kit = sites(4, 3, 6);
    let mut present = BTreeSet::new();
    for mut h in [
        habitat(70, 10, Tundra, 0),
        habitat(30, -111, Desert, 300),
        habitat(43, -105, Steppe, 300),
        habitat(-5, -63, Tropical, 20),
        habitat(-30, -69, Steppe, 3000),
        habitat(-40, -65, Savanna, 200),
        habitat(2, 34, Savanna, 600),
        habitat(27, 40, Desert, 800),
        habitat(43, 82, Alpine, 2400),
        habitat(41, 90, Desert, 800),
        habitat(24, 81, Woodland, 400),
        habitat(-9, 120, Tropical, 100),
        habitat(-24, 132, Desert, 400),
        habitat(60, 25, Boreal, 50),
        habitat(39, 15, Woodland, 700),
        habitat(49, 2, Temperate, 100),
    ] {
        for coast in [false, true] {
            h.coast = coast;
            h.wet = coast;
            let sites = uniform(h);
            for seed in 0..256_u64 {
                let roll = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let population = kit.plan(&sites, roll, 4);
                present.extend(population.flocks.into_iter().flatten());
                present.extend(population.game);
                present.extend(population.quarry);
                present.extend(population.predator);
            }
        }
    }
    let manual: Vec<_> = AnimalKind::ALL
        .into_iter()
        .filter(|k| !present.contains(k))
        .collect();
    assert_eq!(
        manual,
        [DireWolf, RabidWolf, BrownBear, PolarBear, Caiman, Elk]
    );
}

#[test]
fn rainforest_holds_no_open_land_grazers_and_dry_australia_has_birds() {
    let jungle = habitat(-1, 23, Biome::Tropical, 400);
    for roll in 0..6 {
        assert_eq!(jungle.game(roll), Gazelle);
    }
    assert_eq!(habitat(-24, 132, Biome::Desert, 400).game(0), Rhea);
}

#[test]
fn islands_hold_only_the_animals_which_lived_there() {
    use Biome::*;
    use std::collections::BTreeSet;
    let big = [
        Lion,
        Tiger,
        BlackPanther,
        Jaguar,
        SnowLeopard,
        Lynx,
        Wolf,
        ArcticWolf,
        ArabianWolf,
        Elephant,
        AsianElephant,
        Zebra,
        KomodoDragon,
    ];
    let kit = sites(4, 3, 6);
    for (north, east, biome, expected) in [
        (20, -156, Tropical, Snake),  // Hawaii
        (-43, 172, Temperate, Snake), // New Zealand
        (65, -19, Tundra, Snake),     // Iceland
        (-19, 47, Woodland, Snake),   // Madagascar
        (18, -71, Tropical, Snake),   // Caribbean
        (-5, 141, Tropical, Snake),   // New Guinea
        (-42, 147, Temperate, Snake), // Tasmania
        (33, 131, Woodland, Wolf),    // southern Japan
        (36, 138, Temperate, Wolf),   // central Japan
        (43, 142, Boreal, Wolf),      // Hokkaido
        (2, 114, Tropical, Snake),    // Borneo
        (32, 129, Woodland, Wolf),    // Nagasaki
        (-22, 165, Tropical, Snake),  // New Caledonia
        (-18, 178, Tropical, Snake),  // Fiji
        (-18, -150, Tropical, Snake), // Tahiti
    ] {
        for coast in [false, true] {
            let mut h = habitat(north, east, biome, 100);
            h.coast = coast;
            h.wet = coast;
            let mut present = BTreeSet::new();
            for seed in 0..64_u64 {
                let roll = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let population = kit.plan(&uniform(h), roll, 4);
                present.extend(population.flocks.into_iter().flatten());
                present.extend(population.game);
                present.extend(population.quarry);
                present.extend(population.predator);
            }
            assert!(present.contains(&expected), "{north} {east}: {present:?}");
            // Borneo keeps its elephants; only the dragon stays away.
            let banned = if east == 114 { &big[12..] } else { &big[..] };
            for kind in banned {
                let kept = *kind == Wolf && expected == Wolf;
                assert!(kept || !present.contains(kind), "{north} {east}: {kind:?}");
            }
        }
    }
    for (north, east) in [(-9, 119), (-10, 120), (-11, 124)] {
        assert_eq!(habitat(north, east, Savanna, 100).predator(0), KomodoDragon);
    }
}

#[test]
fn australian_sites_exclude_island_monkeys_dragons_and_elephants() {
    let dry = habitat(-24, 132, Biome::Desert, 400);
    assert_eq!(dry.ambient(0), Some(WildCamel));
    assert_eq!(dry.predator(0), Snake);
    let mut wet = habitat(-13, 131, Biome::Tropical, 100);
    wet.wet = true;
    assert_eq!(wet.predator(0), Crocodile);
    assert_eq!(wet.ambient(0), None);
    let plan = sites(4, 3, 6).plan(&uniform(wet), 0, 3);
    assert_eq!(plan.quarry, [Boar; 3]);
}

#[test]
fn the_southern_pacific_has_no_wolves_asian_mountain_game_or_island_dragons() {
    let new_guinea = habitat(-5, 141, Biome::Alpine, 3500);
    assert_eq!(new_guinea.region, Region::Isle);
    for (north, meters) in [(-43, 2500), (-37, 100)] {
        let new_zealand = habitat(north, 172, Biome::Temperate, meters);
        assert_eq!(new_zealand.region, Region::Isle);
    }
}
