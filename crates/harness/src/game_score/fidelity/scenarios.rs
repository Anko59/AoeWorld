//! The scenarios of #2578 as data: what is looked for in a game, what is compared, and what it is
//! called on the site. An id is kept for good, its history hangs on it.

/// How many villagers or men. No number belongs to two sizes of one kind, so that the table shows
/// whether a gap grows with the size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Size {
    pub about: usize,
    pub from: usize,
    pub to: usize,
}

const fn size(about: usize, from: usize, to: usize) -> Size {
    Size { about, from, to }
}

impl Size {
    /// How far `count` is from what the size is named after, if it belongs to it.
    pub fn off(self, count: usize) -> Option<f64> {
        let ratio = count as f64 / self.about as f64;
        (self.from..=self.to)
            .contains(&count)
            .then(|| ratio.ln().abs())
    }
}

impl Scenario {
    /// Whether `wanted` names it: its whole id, or the id up to a dash; nothing names all.
    pub fn is(&self, wanted: &str) -> bool {
        let rest = self.id.strip_prefix(wanted);
        wanted.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    }
}

/// Villagers of a town.
pub(super) const TOWNS: [Size; 3] = [size(20, 11, 34), size(60, 35, 109), size(200, 110, 400)];
/// Men of a marching body, or of the smaller army in a battle.
pub(super) const ARMIES: [Size; 4] = [
    size(100, 55, 173),
    size(300, 174, 547),
    size(1_000, 548, 1_413),
    size(2_000, 1_414, 5_000),
];
/// Men who march through a gap; so many are far wider than it.
pub(super) const THRONG: Size = size(300, 55, 5_000);
/// Warships of the smaller fleet in a battle at sea.
pub(super) const FLEET: Size = size(30, 5, 1_000);

/// What a moment is of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    /// A town with a Steward and no enemy in sight.
    Town(Size),
    /// The same with a Farm for every other villager at least: what grew by itself is eaten.
    LateTown,
    /// A town with a Steward and a few enemies in it who strike.
    Raid,
    /// Men of one realm on a long way.
    March(Size),
    /// Men of one realm whose way leads through a gap: there is no wider way around.
    Passage,
    /// Two armies that fight each other, the smaller of this size.
    Battle(Size),
    Mixed,
    /// A town with walls, Towers or a Castle and an enemy army that strikes in it.
    Siege,
    /// Two fleets that fight each other.
    Fleet,
    /// Soldiers aboard ships near an enemy's shore that is defended.
    Landing,
    /// All realms of a nightly game, each led by its computer player.
    Whole,
    /// The fishing boats of a realm around a Dock, with no enemy ship in sight.
    Fishing,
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
    /// The runs that are not watched throughout are looked at every other minute instead of never.
    pub glances: bool,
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
    also("houses", "Of them Houses", "buildings"),
    also("farms", "Of them Farms", "buildings"),
];

const RAID: &[Figure] = &[
    main("killed", "Villagers killed", "% of those at the start"),
    main("raiders_lost", "Raiders killed", "% of them"),
    main("raided", "The last raider leaves or falls after", "seconds"),
    main("food", "Food brought home", "per villager and minute"),
    also("wood", "Wood brought home", "per villager and minute"),
    also("idle", "Villagers standing idle", "% of their time"),
    also("villagers", "Villagers at the end", "villagers"),
    also("razed", "Buildings lost, Farms aside", "buildings"),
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

const PASSAGE: &[Figure] = &[
    main("first", "The first arrives after", "seconds"),
    main(
        "stream",
        "From then until 95 of 100 have arrived",
        "seconds",
    ),
    main("missing", "Never arrived", "% of the men"),
    main(
        "ordered",
        "Arrive in the order they stood",
        "% of all pairs",
    ),
    also("fullest", "Men on the fullest tile on the way", "men"),
    also("fallen", "Fell on the way", "% of the men"),
    also("from_goal", "Stand from the goal at the end", "tiles"),
];

const SEA_BATTLE: &[Figure] = &[
    main("won_large", "The larger fleet wins", "won"),
    main("lost_large", "Lost by the larger fleet", "% of its ships"),
    main("lost_small", "Lost by the smaller fleet", "% of its ships"),
    main("length", "From the first ship lost to the last", "seconds"),
    also("undecided", "Neither fleet is beaten", "won"),
    also("first_loss", "First ship sinks after", "seconds"),
    also(
        "fought_large",
        "Of the larger fleet took part",
        "% of its ships",
    ),
    also(
        "fought_small",
        "Of the smaller fleet took part",
        "% of its ships",
    ),
];

const WHOLE: &[Figure] = &[
    main(
        "order",
        "Realms in the same order of size as in the watched games",
        "% of all pairs",
    ),
    main("food", "Food brought home", "per villager and minute"),
    main("wood", "Wood brought home", "per villager and minute"),
    main("lost", "Soldiers lost", "men"),
    also("gold", "Gold brought home", "per villager and minute"),
    also("people", "People at the end", "people"),
    also("soldiers", "Soldiers at the end", "men"),
    also("buildings", "Buildings at the end", "buildings"),
    also("realms", "Realms with a Town Center at the end", "realms"),
];

const FISHING: &[Figure] = &[
    main("fish", "Fish brought in", "food per boat and minute"),
    main("idle", "Boats lying idle", "% of their time"),
    main("boats", "Boats at the end", "boats"),
];

const LANDING: &[Figure] = &[
    main("landed", "Men who step ashore", "% of those aboard"),
    main("ashore", "The last of them is ashore after", "seconds"),
    main("lost_party", "Lost by the landing", "% of its men"),
    main("lost_defenders", "Lost by the defenders", "% of their men"),
    also("first", "The first man is ashore after", "seconds"),
    also("ships", "Transport ships sunk", "% of them"),
    also(
        "razed",
        "Buildings of the defenders lost, Farms aside",
        "buildings",
    ),
];

const SIEGE: &[Figure] = &[
    main(
        "breach",
        "The first wall, Tower or Castle falls after",
        "seconds",
    ),
    main("razed", "Buildings lost, Farms aside", "% of them"),
    main("lost_attackers", "Lost by the attackers", "% of their men"),
    main("lost_defenders", "Lost by the defenders", "% of their men"),
    also("works", "Walls, Towers and Castles lost", "% of them"),
    also("last", "The last building falls after", "seconds"),
    also("taken", "No Town Center is left", "won"),
    also("killed", "Villagers killed", "% of those at the start"),
];

/// The kinds of men as `aoe_simulation::army_class` numbers them.
pub(super) const CLASSES: [&str; 5] = ["foot", "archers", "horse", "siege", "others"];

const BATTLE: &[Figure] = &[
    main("holds_large", "Larger army holds the tower ground", "won"),
    main("holds_small", "Smaller army holds the tower ground", "won"),
    also(
        "goods_large",
        "Goods delivered for the larger army’s realm",
        "goods",
    ),
    also(
        "goods_small",
        "Goods delivered for the smaller army’s realm",
        "goods",
    ),
    also("towers", "Towers still standing", "towers"),
    also(
        "recovered",
        "Health gained between one-second samples",
        "HP",
    ),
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

const fn town(id: &'static str, name: &'static str, size: Size) -> Scenario {
    Scenario {
        id,
        name,
        what: "A town of a real game, led by its Steward alone",
        kind: Kind::Town(size),
        glances: false,
        figures: TOWN,
    }
}

const fn march(id: &'static str, name: &'static str, size: Size) -> Scenario {
    Scenario {
        id,
        name,
        what: "Soldiers of a real game, on a way of 90 to 320 tiles they had been sent on",
        kind: Kind::March(size),
        glances: false,
        figures: MARCH,
    }
}

const fn battle(id: &'static str, name: &'static str, size: Size) -> Scenario {
    Scenario {
        id,
        name,
        what: "Two armies in the middle of a fight in a real game, with the orders they had",
        kind: Kind::Battle(size),
        glances: false,
        figures: BATTLE,
    }
}

const fn glances(
    id: &'static str,
    name: &'static str,
    kind: Kind,
    figures: &'static [Figure],
) -> Scenario {
    Scenario {
        id,
        name,
        what: "Looked at every other minute, against the same looked at all the time",
        kind,
        glances: true,
        figures,
    }
}

pub(super) const SCENARIOS: &[Scenario] = &[
    town("e1-20", "A town of 11 to 34 villagers", TOWNS[0]),
    town("e1-60", "A town of 35 to 109 villagers", TOWNS[1]),
    town("e1-200", "A town of 110 to 400 villagers", TOWNS[2]),
    Scenario {
        id: "e2",
        name: "A late town that lives on Farms",
        what: "A town of a real game with a Farm for every other villager, led by its Steward",
        kind: Kind::LateTown,
        glances: false,
        figures: TOWN,
    },
    Scenario {
        id: "e3",
        name: "A town under a raid",
        what: "A town of a real game with 3 to 60 enemies in it, led by its Steward",
        kind: Kind::Raid,
        glances: false,
        figures: RAID,
    },
    march("m1-100", "55 to 173 men on a long way", ARMIES[0]),
    march("m1-300", "174 to 547 men on a long way", ARMIES[1]),
    march("m1-1000", "548 to 1,413 men on a long way", ARMIES[2]),
    march("m1-2000", "1,414 to 5,000 men on a long way", ARMIES[3]),
    Scenario {
        id: "m2",
        name: "An army through a narrow passage",
        what: "Soldiers of a real game whose way leads through a gap of at most five tiles",
        kind: Kind::Passage,
        glances: false,
        figures: PASSAGE,
    },
    battle(
        "f1-100",
        "Battle, 55 to 173 men in the smaller army",
        ARMIES[0],
    ),
    battle(
        "f1-300",
        "Battle, 174 to 547 men in the smaller army",
        ARMIES[1],
    ),
    battle(
        "f1-1000",
        "Battle, 548 to 1,413 men in the smaller army",
        ARMIES[2],
    ),
    battle(
        "f1-2000",
        "Battle, 1,414 to 5,000 men in the smaller army",
        ARMIES[3],
    ),
    Scenario {
        id: "f3",
        name: "Mixed armies at a tower",
        what: "Two real armies with siege. Their lines advance against one another, each with wounded men and two extra Monks. More troops within twelve tiles of the tower hold the ground.",
        kind: Kind::Mixed,
        glances: false,
        figures: BATTLE,
    },
    Scenario {
        id: "b1",
        name: "A fortified town is attacked",
        what: "A town of a real game with walls, Towers or a Castle and an enemy army in it",
        kind: Kind::Siege,
        glances: false,
        figures: SIEGE,
    },
    Scenario {
        id: "n1",
        name: "A battle at sea",
        what: "Two fleets in the middle of a fight in a real game, each ship with its target",
        kind: Kind::Fleet,
        glances: false,
        figures: SEA_BATTLE,
    },
    Scenario {
        id: "n2",
        name: "A landing under fire",
        what: "Soldiers on ships off an enemy's shore in a real game, landed and sent to attack",
        kind: Kind::Landing,
        glances: false,
        figures: LANDING,
    },
    Scenario {
        id: "n3",
        name: "Fishing for half an hour",
        what: "The boats of a real game around their Dock, with the work they had",
        kind: Kind::Fishing,
        glances: false,
        figures: FISHING,
    },
    Scenario {
        id: "w1",
        name: "A whole game of computer players",
        what: "Every realm of a nightly game, played on by its computer player",
        kind: Kind::Whole,
        glances: false,
        figures: WHOLE,
    },
    glances(
        "t1-town",
        "A town looked at now and then",
        Kind::Town(TOWNS[1]),
        TOWN,
    ),
    glances(
        "t1-march",
        "A march looked at now and then",
        Kind::March(ARMIES[1]),
        MARCH,
    ),
    glances(
        "t1-battle",
        "A battle looked at now and then",
        Kind::Battle(ARMIES[1]),
        BATTLE,
    ),
];
