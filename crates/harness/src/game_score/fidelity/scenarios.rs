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
        wanted.is_empty()
            || (wanted == "cuts" && self.kind != Kind::Whole)
            || self.kind.group() == wanted
            || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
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
    Alarm,
    /// Men of one realm on a long way.
    March(Size),
    /// Men of one realm whose way leads through a gap: there is no wider way around.
    Passage,
    /// Two armies that fight each other, the smaller of this size.
    Battle(Size),
    Mixed,
    Uphill,
    Reinforced,
    Combined,
    Trade,
    /// A town with walls, Towers or a Castle and an enemy army that strikes in it.
    Siege,
    Relief,
    Frontier,
    /// Two fleets that fight each other.
    Fleet,
    /// Soldiers aboard ships near an enemy's shore that is defended.
    Landing,
    Expedition,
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

mod figures;
pub(super) use figures::CLASSES;
use figures::*;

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
        id: "e4",
        name: "A working town takes shelter",
        what: "A raid targets a damaged Town Center. Call up to ten workers inside. After one minute release them and order repairs. Hold it and drive the raiders beyond twelve tiles.",
        kind: Kind::Alarm,
        glances: false,
        figures: ALARM,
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
        id: "f2-uphill",
        name: "Uphill fights",
        what: "A soldier targets an enemy on higher ground.",
        kind: Kind::Uphill,
        glances: false,
        figures: BATTLE,
    },
    Scenario {
        id: "f2-reinforced",
        name: "Reinforced fights",
        what: "Call nearby reserves into an ongoing fight.",
        kind: Kind::Reinforced,
        glances: false,
        figures: BATTLE,
    },
    Scenario {
        id: "f3-field",
        name: "Siege and healers",
        what: "Mixed troops, siege and Monks already in the field.",
        kind: Kind::Combined,
        glances: false,
        figures: BATTLE,
    },
    Scenario {
        id: "n3-trade",
        name: "Sea trade",
        what: "Trade Cogs sailing between two realms’ Docks.",
        kind: Kind::Trade,
        glances: false,
        figures: TRADE,
    },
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
        id: "b2",
        name: "Relief of a Castle",
        what: "Attack the gate of a walled town. After one minute recall a column of defenders from the outskirts. Hold the Castle and clear the twelve tiles around it.",
        kind: Kind::Relief,
        glances: false,
        figures: RELIEF,
    },
    Scenario {
        id: "b3",
        name: "A frontier between kingdoms",
        what: "Three to five realms from a late AI game. Fill missing offices at their towns. Enemy soldiers attack the central Town Center. Which towns change hands?",
        kind: Kind::Frontier,
        glances: false,
        figures: FRONTIER,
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
        id: "n4",
        name: "Two transports assault a defended shore",
        what: "Add two transports with twelve soldiers each beside a fishing boat. Land on the defended shore and outnumber the defenders within twelve tiles of the target.",
        kind: Kind::Expedition,
        glances: false,
        figures: EXPEDITION,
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
        what: "Every AI realm plays on from the same start. Compare goods delivered and stored, minutes with empty stores, losses and control of the original towns.",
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

impl Kind {
    pub fn group(self) -> &'static str {
        match self {
            Self::Town(_) | Self::LateTown => "town",
            Self::Raid | Self::Alarm => "raid",
            Self::March(_) | Self::Passage => "march",
            Self::Battle(_) | Self::Mixed | Self::Fleet => "battle",
            Self::Siege | Self::Frontier => "siege",
            Self::Relief => "relief",
            Self::Landing | Self::Expedition => "landing",
            Self::Fishing => "fishing",
            Self::Uphill => "uphill",
            Self::Reinforced => "reinforced",
            Self::Combined => "combined",
            Self::Trade => "trade",
            Self::Whole => "whole",
        }
    }
}
