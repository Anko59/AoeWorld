//! The war camp: one click lays out a group of ordinary buildings, each with
//! its own building order. By default it mixes the military buildings.
use super::*;
use aoe_protocol::{GameplayBuildingState, Stockpile};

/// Free tiles between two buildings, so that armies walk out between them.
const STREET: i32 = 2;
const HOUSE_GAP: i32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Compound {
    kinds: &'static [BuildingKind],
    count: usize,
}

/// The choices in the order of `camp.js`: the war camp, then a block of each kind.
const CHOICES: [&[BuildingKind]; 5] = [
    &[
        BuildingKind::Barracks,
        BuildingKind::ArcheryRange,
        BuildingKind::Stable,
        BuildingKind::SiegeWorkshop,
    ],
    &[BuildingKind::Barracks],
    &[BuildingKind::ArcheryRange],
    &[BuildingKind::Stable],
    &[BuildingKind::SiegeWorkshop],
];

/// What a click would lay out now.
#[derive(Default)]
pub(in super::super) struct Plan {
    pub sites: Vec<(BuildingKind, TileCoord)>,
    pub cost: Stockpile,
    /// Sites left out because the ground is taken, unexplored or not loaded.
    pub blocked: Vec<(BuildingKind, TileCoord)>,
    /// Sites left out because the stock does not pay for them.
    pub unpaid: usize,
}

/// A block of `count` buildings of `kinds` in turn, a house for each behind
/// them, centred on `at`. Every building is followed by its house: whatever is
/// left out, the rest keeps room for the men it trains.
pub(crate) fn layout(
    kinds: &[BuildingKind],
    count: usize,
    at: TileCoord,
    size: impl Fn(BuildingKind) -> [i32; 2],
) -> Vec<(BuildingKind, TileCoord)> {
    if kinds.is_empty() || count == 0 {
        return Vec::new();
    }
    let widest = |axis: usize| kinds.iter().map(|&kind| size(kind)[axis]).max();
    let plot = [0, 1].map(|axis| widest(axis).unwrap_or(1) + STREET);
    let house = size(BuildingKind::House).map(|side| side + HOUSE_GAP);
    let columns = (1..).find(|n| n * n >= count).unwrap_or(1) as i32;
    let rows = (count as i32 + columns - 1) / columns;
    let width = columns * plot[0];
    let per_row = (width / house[0]).max(1);
    let house_rows = (count as i32 + per_row - 1) / per_row;
    let depth = rows * plot[1] + house_rows * house[1];
    let corner = [at.x - width / 2, at.y - depth / 2];
    (0..count as i32)
        .flat_map(|i| {
            let building = TileCoord::new(
                corner[0] + i % columns * plot[0],
                corner[1] + i / columns * plot[1],
            );
            let home = TileCoord::new(
                corner[0] + i % per_row * house[0],
                corner[1] + rows * plot[1] + i / per_row * house[1],
            );
            [
                (kinds[i as usize % kinds.len()], building),
                (BuildingKind::House, home),
            ]
        })
        .collect()
}

/// Which of `crew` villagers take the site `index` of `sites`, and whether it
/// is the first one given to them. A larger crew splits into even gangs; a
/// smaller one shares the sites, each villager keeping to neighbouring ones.
pub(crate) fn gang(crew: usize, sites: usize, index: usize) -> (std::ops::Range<usize>, bool) {
    if crew == 0 || index >= sites {
        return (0..0, true);
    }
    let start = |index: usize| index * crew / sites;
    let first = start(index);
    let end = start(index + 1).max(first + 1);
    (first..end, index == 0 || start(index - 1) != first)
}

fn size(kind: BuildingKind) -> [i32; 2] {
    let rules = building_ui::rules(kind);
    [rules.side, rules.depth]
}

fn overlaps(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

/// Every site of the armed compound around `at`, whatever stands there.
pub(super) fn sites(client: &Client, at: TileCoord) -> Vec<(BuildingKind, TileCoord)> {
    let Some(compound) = client.village.compound else {
        return Vec::new();
    };
    let kinds: Vec<_> = compound
        .kinds
        .iter()
        .copied()
        .filter(|&kind| enabled(client, kind, 1))
        .collect();
    layout(&kinds, compound.count, at, size)
}

pub(in super::super) fn plan(client: &Client, at: TileCoord) -> Plan {
    let sites = sites(client, at);
    let Some(player) = client
        .village
        .players
        .iter()
        .find(|p| p.player == owner(client))
    else {
        return Plan::default();
    };
    // A late match knows 180,000 buildings: look once for those in the block.
    let block = sites.iter().fold(None, |block: Option<TileRect>, site| {
        let [side, depth] = size(site.0);
        let own = TileRect::from_xywh(site.1.x, site.1.y, side, depth);
        Some(block.map_or(own, |block| {
            TileRect::new(
                TileCoord::new(block.min.x.min(own.min.x), block.min.y.min(own.min.y)),
                TileCoord::new(block.max.x.max(own.max.x), block.max.y.max(own.max.y)),
            )
        }))
    });
    let near: Vec<&GameplayBuildingState> = client
        .village
        .buildings
        .iter()
        .filter(|b| block.is_some_and(|block| overlaps(b.footprint, block)))
        .collect();
    let (free, blocked): (Vec<_>, Vec<_>) = sites.into_iter().partition(|&(kind, origin)| {
        valid_among(client, kind, origin, |tile| {
            near.iter().any(|b| b.contains_tile(tile))
        })
    });
    let plan = pay(free, player.stockpile, |kind| {
        building_ui::availability::price(kind, player.researched)
    });
    Plan { blocked, ..plan }
}

/// Which of `sites` the stock pays for, in turn. A building it does not pay
/// for takes the house behind it along: houses alone make no camp.
fn pay(
    sites: Vec<(BuildingKind, TileCoord)>,
    stock: Stockpile,
    price: impl Fn(BuildingKind) -> Stockpile,
) -> Plan {
    let mut plan = Plan::default();
    let mut short = false;
    for (kind, origin) in sites {
        let price = price(kind);
        let cost = Stockpile {
            food: plan.cost.food.saturating_add(price.food),
            wood: plan.cost.wood.saturating_add(price.wood),
            gold: plan.cost.gold.saturating_add(price.gold),
            stone: plan.cost.stone.saturating_add(price.stone),
        };
        let paid = building_ui::affordable(stock, cost);
        if kind != BuildingKind::House {
            short = !paid;
        }
        if paid && !short {
            plan.cost = cost;
            plan.sites.push((kind, origin));
        } else {
            plan.unpaid += 1;
        }
    }
    plan
}

/// What the plan lays out, costs and leaves out, for the panel.
pub(in super::super) fn describe(plan: &Plan) -> String {
    let houses = plan
        .sites
        .iter()
        .filter(|site| site.0 == BuildingKind::House)
        .count();
    let Stockpile {
        food,
        wood,
        gold,
        stone,
    } = plan.cost;
    let price: Vec<_> = [
        (food, "food"),
        (wood, "wood"),
        (gold, "gold"),
        (stone, "stone"),
    ]
    .into_iter()
    .filter(|(amount, _)| *amount > 0)
    .map(|(amount, name)| format!("{amount} {name}"))
    .collect();
    let mut text = if plan.sites.is_empty() {
        "Nothing of this can be built here".to_owned()
    } else {
        format!(
            "{} military buildings and {houses} houses · {}",
            plan.sites.len() - houses,
            price.join(" · ")
        )
    };
    if !plan.blocked.is_empty() {
        text += &format!(" · {} do not fit here", plan.blocked.len());
    }
    if plan.unpaid > 0 {
        text += &format!(" · the stock does not pay for {}", plan.unpaid);
    }
    text
}

/// Arms the compound of a panel icon; its first buildable kind stands for it
/// wherever one armed building is asked for.
pub(crate) fn arm_compound(client: &mut Client, choice: usize, count: usize) {
    let Some(&kinds) = CHOICES.get(choice) else {
        return;
    };
    let first = kinds.iter().copied().find(|&kind| enabled(client, kind, 1));
    if let Some(first) = first {
        arm(client, first);
        // The server takes this many orders at once: a building and its house each.
        let most = aoe_protocol::HUMAN_COMMAND_BURST / 2;
        client.village.compound = Some(Compound {
            kinds,
            count: count.clamp(1, most),
        });
    }
}

/// Gives one ordinary building order for each site, sharing the selected
/// villagers out over them.
pub(super) fn place(client: &mut Client, at: TileCoord, shift: bool) {
    let sites = plan(client, at).sites;
    let crew = builders(client);
    if sites.is_empty() || !builder_group_fits(client, crew.len()) {
        return;
    }
    let far = crate::playground::game::strategic::active(client);
    let count = sites.len();
    for (index, (kind, origin)) in sites.into_iter().enumerate() {
        let (gang, first) = gang(crew.len(), count, index);
        let sequence = client.next_sequence;
        let order = Message::BuildOrder {
            sequence,
            builder_ids: crew[gang].to_vec(),
            kind,
            origin,
            queued: shift || !first,
        };
        if !send(client, order) {
            break;
        }
        if far {
            let pending = &mut client.village.pending_far_builds;
            pending.insert(sequence, crew.len());
        }
    }
    if !client.village.pending_far_builds.is_empty() {
        strategic::submitting();
    }
    if !shift {
        cancel(client);
    }
}

#[cfg(test)]
mod tests;
