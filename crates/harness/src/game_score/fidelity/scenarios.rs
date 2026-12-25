//! The scenarios of #2578 as data: what is looked for in a game, what is compared, and what it is
//! called on the site. An id is kept for good, its history hangs on it.

/// What a moment is of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Town,
    /// About so many men on a long way.
    March(usize),
    /// Two armies that fight each other, the smaller of at least and at most so many men.
    Battle([usize; 2]),
}

/// One thing compared.
#[derive(Debug)]
pub(super) struct Figure {
    pub id: &'static str,
    pub label: &'static str,
    /// `won` for a share of runs, else what is counted.
    pub unit: &'static str,
    /// One of the few the scenario is judged by.
    pub main: bool,
}

#[derive(Debug)]
pub(super) struct Scenario {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub kind: Kind,
    pub figures: &'static [Figure],
}

const fn main(id: &'static str, label: &'static str, unit: &'static str) -> Figure {
    Figure {
        id,
        label,
        unit,
        main: true,
    }
}

const fn also(id: &'static str, label: &'static str, unit: &'static str) -> Figure {
    Figure {
        id,
        label,
        unit,
        main: false,
    }
}

const TOWN: &[Figure] = &[
    main("food", "Food brought home", "per villager and minute"),
    main("wood", "Wood brought home", "per villager and minute"),
    main("villagers", "Villagers at the end", "villagers"),
    also("gold", "Gold brought home", "per villager and minute"),
    also("stone", "Stone brought home", "per villager and minute"),
    also("idle", "Villagers standing idle", "% of their time"),
    also("buildings", "Buildings finished meanwhile", "buildings"),
];

const MARCH: &[Figure] = &[
    main("half", "Half have arrived after", "seconds"),
    main("most", "95 of 100 have arrived after", "seconds"),
    main("missing", "Never arrived", "% of the men"),
    also("first", "The first arrives after", "seconds"),
    also("fallen", "Fell on the way", "% of the men"),
    also("from_goal", "Stand from the goal at the end", "tiles"),
    also("per_tile", "Men on one tile at the end", "men"),
];

/// The kinds of men as `aoe_simulation::army_class` numbers them.
pub(super) const CLASSES: [&str; 5] = ["foot", "archers", "horse", "siege", "others"];

const BATTLE: &[Figure] = &[
    main("won_large", "The larger army wins", "won"),
    main("lost_large", "Lost by the larger army", "% of its men"),
    main("lost_small", "Lost by the smaller army", "% of its men"),
    main("length", "From the first man lost to the last", "seconds"),
    also("undecided", "Neither army is beaten", "won"),
    also("first_loss", "First man falls after", "seconds"),
    also(
        "fought_large",
        "Of the larger army took part",
        "% of its men",
    ),
    also(
        "fought_small",
        "Of the smaller army took part",
        "% of its men",
    ),
    also(
        "health_large",
        "Health left of the larger army's living",
        "%",
    ),
    also(
        "health_small",
        "Health left of the smaller army's living",
        "%",
    ),
    also("lost_large_foot", "Lost by the larger: foot", "% of them"),
    also(
        "lost_large_archers",
        "Lost by the larger: archers",
        "% of them",
    ),
    also("lost_large_horse", "Lost by the larger: horse", "% of them"),
    also("lost_large_siege", "Lost by the larger: siege", "% of them"),
    also(
        "lost_large_others",
        "Lost by the larger: others",
        "% of them",
    ),
    also("lost_small_foot", "Lost by the smaller: foot", "% of them"),
    also(
        "lost_small_archers",
        "Lost by the smaller: archers",
        "% of them",
    ),
    also(
        "lost_small_horse",
        "Lost by the smaller: horse",
        "% of them",
    ),
    also(
        "lost_small_siege",
        "Lost by the smaller: siege",
        "% of them",
    ),
    also(
        "lost_small_others",
        "Lost by the smaller: others",
        "% of them",
    ),
];

const fn march(id: &'static str, name: &'static str, men: usize) -> Scenario {
    Scenario {
        id,
        name,
        what: "Soldiers of a real game, on a way of 90 to 320 tiles they had been sent on",
        kind: Kind::March(men),
        figures: MARCH,
    }
}

const fn battle(id: &'static str, name: &'static str, sizes: [usize; 2]) -> Scenario {
    Scenario {
        id,
        name,
        what: "Two armies in the middle of a fight in a real game, with the orders they had",
        kind: Kind::Battle(sizes),
        figures: BATTLE,
    }
}

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        id: "e1",
        name: "A town for 30 minutes",
        what: "A town of 10 to 60 villagers from a real game, led by its Steward alone",
        kind: Kind::Town,
        figures: TOWN,
    },
    march("m1-100", "55 to 180 men on a long way", 100),
    march("m1-500", "275 to 900 men on a long way", 500),
    march("m1-2000", "1,100 to 3,600 men on a long way", 2_000),
    battle(
        "f1-200",
        "Battle, 60 to 450 men in the smaller army",
        [60, 450],
    ),
    battle(
        "f1-1000",
        "Battle, 450 to 5,000 men in the smaller army",
        [450, 5_000],
    ),
];
