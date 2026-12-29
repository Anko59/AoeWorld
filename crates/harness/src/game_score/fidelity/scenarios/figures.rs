//! Named measurements shared by the scenario catalogue.
use super::{Figure, also, main};
pub(super) const TOWN: &[Figure] = &[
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

pub(super) const ALARM: &[Figure] = &[
    main("held", "Town Center held and attackers driven away", "won"),
    also("stood", "Town Center still held", "won"),
    also("sheltered", "Called workers seen inside", "villagers"),
    also("called", "Working villagers called to shelter", "villagers"),
    also("repaired", "Health regained by the Town Center", "HP"),
    also("resumed", "A sheltered worker returns to work", "won"),
    also(
        "back",
        "First sheltered worker back after release",
        "seconds",
    ),
    main("killed", "Villagers killed", "% of those at the start"),
    main("raiders_lost", "Raiders killed", "% of them"),
    main("raided", "The last raider leaves or falls after", "seconds"),
    main("food", "Food brought home", "per villager and minute"),
    also("wood", "Wood brought home", "per villager and minute"),
    also("razed", "Buildings lost, Farms aside", "buildings"),
];
pub(super) const RAID: &[Figure] = &[
    main("killed", "Villagers killed", "% of those at the start"),
    main("raiders_lost", "Raiders killed", "% of them"),
    main("raided", "The last raider leaves or falls after", "seconds"),
    main("food", "Food brought home", "per villager and minute"),
    also("wood", "Wood brought home", "per villager and minute"),
    also("idle", "Villagers standing idle", "% of their time"),
    also("villagers", "Villagers at the end", "villagers"),
    also("razed", "Buildings lost, Farms aside", "buildings"),
];

pub(super) const MARCH: &[Figure] = &[
    main("half", "Half have arrived after", "seconds"),
    main("most", "95 of 100 have arrived after", "seconds"),
    main("missing", "Never arrived", "% of the men"),
    also("first", "The first arrives after", "seconds"),
    also("fallen", "Fell on the way", "% of the men"),
    also("from_goal", "Stand from the goal at the end", "tiles"),
    also("per_tile", "Men on one tile at the end", "men"),
];

pub(super) const PASSAGE: &[Figure] = &[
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

pub(super) const SEA_BATTLE: &[Figure] = &[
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

pub(super) const WHOLE: &[Figure] = &[
    main(
        "held",
        "Starting Town Centers still held by the same realm",
        "% of them",
    ),
    main(
        "hungry",
        "Town-owning realms with no food in store",
        "% of realm-minutes",
    ),
    also(
        "timber",
        "Town-owning realms with no wood in store",
        "% of realm-minutes",
    ),
    also("villagers_lost", "Villagers lost", "villagers"),
    also("stone", "Stone brought home", "per villager and minute"),
    also("stored_food", "Food left in store", "food"),
    also("stored_wood", "Wood left in store", "wood"),
    also("stored_gold", "Gold left in store", "gold"),
    also("stored_stone", "Stone left in store", "stone"),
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

pub(super) const FISHING: &[Figure] = &[
    main("fish", "Fish brought in", "food per boat and minute"),
    main("idle", "Boats lying idle", "% of their time"),
    main("boats", "Boats at the end", "boats"),
];

pub(super) const LANDING: &[Figure] = &[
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
pub(super) const EXPEDITION: &[Figure] = &[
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
    main(
        "held",
        "More landing troops than defenders near the target",
        "won",
    ),
    also("goods", "Goods delivered by the defending realm", "goods"),
];

pub(super) const FRONTIER: &[Figure] = &[
    main("held", "Original owner keeps the central town", "won"),
    main("captured", "Town Centers seen changing hands", "towns"),
    main(
        "kept",
        "Town Centers still held by their original realm",
        "% of towns",
    ),
    main("lost_attackers", "Lost by the attackers", "% of their men"),
    main("lost_defenders", "Lost by the defenders", "% of their men"),
    also("killed", "Villagers killed", "% of those at the start"),
    also("capture", "First town to change hands after", "seconds"),
    also("goods", "Goods delivered across the kingdoms", "goods"),
    also("defeated", "Kingdoms defeated", "realms"),
    also("kings", "Kings at the start", "kings"),
    also("governors", "Seated Governors at the start", "governors"),
    also("stewards", "Stewards at the start", "stewards"),
];
pub(super) const SIEGE: &[Figure] = &[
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
pub(super) const RELIEF: &[Figure] = &[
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
    main("held", "Castle held with the attackers driven off", "won"),
    also("castle", "Castle still held", "won"),
    also("gate", "Gate still held", "won"),
    also("called", "Reserves called after a minute", "soldiers"),
    also("arrived", "Reinforcements reaching the Castle", "soldiers"),
    also("relief", "First arrival after the call", "seconds"),
    also("goods", "Goods delivered by the defenders", "goods"),
];

/// The kinds of men as `aoe_simulation::army_class` numbers them.
pub(in super::super) const CLASSES: [&str; 5] = ["foot", "archers", "horse", "siege", "others"];

pub(super) const TRADE: &[Figure] = &[
    main("sea_gold", "Gold earned by Trade Cogs", "gold"),
    main("cogs", "Starting Trade Cogs still afloat", "ships"),
    also("idle", "Starting Trade Cogs idle", "% of time afloat"),
];

pub(super) const BATTLE: &[Figure] = &[
    main("joined", "Called reserves reaching the fight", "%"),
    also("called", "Reserves called", "soldiers"),
    also("arrival", "First reserve arrives after", "seconds"),
    also("monks", "Monks still in the field", "Monks"),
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
