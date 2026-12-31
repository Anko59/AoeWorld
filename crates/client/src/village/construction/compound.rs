//! The war camp: one click lays out a group of ordinary buildings, each with
//! its own building order. By default it mixes the military buildings; a
//! player may lay out camps of their own (`editor.rs`).
use super::*;
use aoe_core::{CampOrder, CampPiece, CampShape, CampSite, camp_orders};
use aoe_protocol::{HUMAN_COMMAND_BURST, Stockpile};
use std::collections::BTreeSet;

/// Free tiles between two buildings, so that armies walk out between them.
const STREET: i32 = 2;
const HOUSE_GAP: i32 = 1;

/// The armed camp: its buildings around the pointer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Compound {
    sites: Vec<CampSite>,
    /// Buildings left out until their age and the buildings they need are there.
    later: usize,
}

/// One order of a placed camp that waits for its turn.
pub(crate) struct Unsent {
    order: CampOrder,
    crew: Vec<EntityId>,
    queued: bool,
    far: bool,
}

/// The choices in the order of `camp.js`: the war camp, then a block of each kind.
pub(super) const CHOICES: [&[BuildingKind]; 5] = [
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
    pub sites: Vec<CampSite>,
    pub cost: Stockpile,
    /// Sites left out because the ground is taken, unexplored or not loaded.
    pub blocked: Vec<CampSite>,
    /// Sites left out because the stock does not pay for them.
    pub unpaid: usize,
    pub later: usize,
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

pub(super) fn size(kind: BuildingKind) -> [i32; 2] {
    let rules = building_ui::rules(kind);
    [rules.side, rules.depth]
}

pub(super) fn kind_of(code: u8) -> Option<BuildingKind> {
    BuildingKind::from_code(code)
}

/// How a building stands in a camp; none for one that has no place in it.
pub(super) fn shape(code: u8) -> Option<CampShape> {
    let kind = aoe_simulation::BuildingKind::from_code(code)?;
    let menu = building_ui::content::menu_rules();
    let entry = menu.building(kind)?;
    if entry.shoreline || !entry.buildable {
        return None;
    }
    Some(CampShape {
        size: size(kind_of(code)?),
        piece: kind.camp_piece()?,
    })
}

pub(super) fn footprint(site: &CampSite) -> Option<TileRect> {
    Some(site.rect(shape(site.kind)?))
}

/// The buildings of `kinds` in a block around the middle of a camp.
pub(super) fn block(kinds: &[BuildingKind], count: usize) -> Vec<CampSite> {
    layout(kinds, count, TileCoord::new(0, 0), size)
        .into_iter()
        .map(|(kind, at)| CampSite {
            kind: kind as u8,
            at,
            turned: false,
        })
        .collect()
}

/// Every site of the armed camp around `at`, whatever stands there.
pub(super) fn sites(client: &Client, at: TileCoord) -> Vec<CampSite> {
    let Some(compound) = &client.village.compound else {
        return Vec::new();
    };
    let sites = compound.sites.iter();
    sites
        .map(|site| CampSite {
            at: TileCoord::new(
                site.at.x.saturating_add(at.x),
                site.at.y.saturating_add(at.y),
            ),
            ..*site
        })
        .collect()
}

pub(in super::super) fn plan(client: &Client, at: TileCoord) -> Plan {
    let sites = sites(client, at);
    let players = &client.village.players;
    let Some(player) = players.iter().find(|p| p.player == owner(client)) else {
        return Plan::default();
    };
    // A late match knows 180,000 buildings: look once for those in the camp.
    let area = sites.iter().filter_map(footprint).reduce(|a, b| {
        TileRect::new(
            TileCoord::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
            TileCoord::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
        )
    });
    let near = area.map_or_else(Vec::new, |area| standing(client, area));
    let (mut free, mut blocked) = (Vec::new(), Vec::new());
    for site in sites {
        let (Some(kind), Some(rect)) = (kind_of(site.kind), footprint(&site)) else {
            continue;
        };
        if fits(client, kind, rect, &near) {
            free.push((kind, site));
        } else {
            blocked.push(site);
        }
    }
    let plan = pay(free, player.stockpile, |kind| {
        building_ui::availability::price(kind, player.researched)
    });
    Plan {
        blocked,
        later: client.village.compound.as_ref().map_or(0, |c| c.later),
        ..plan
    }
}

/// Which of `sites` the stock pays for, in turn. A building it does not pay
/// for takes the house right behind it along: houses alone make no camp.
fn pay(
    sites: Vec<(BuildingKind, CampSite)>,
    stock: Stockpile,
    price: impl Fn(BuildingKind) -> Stockpile,
) -> Plan {
    let mut plan = Plan::default();
    let mut short = false;
    for (kind, site) in sites {
        let price = price(kind);
        let cost = Stockpile {
            food: plan.cost.food.saturating_add(price.food),
            wood: plan.cost.wood.saturating_add(price.wood),
            gold: plan.cost.gold.saturating_add(price.gold),
            stone: plan.cost.stone.saturating_add(price.stone),
        };
        let alone = short && kind == BuildingKind::House;
        let paid = !alone && building_ui::affordable(stock, cost);
        short = !paid && kind != BuildingKind::House;
        if paid {
            plan.cost = cost;
            plan.sites.push(site);
        } else {
            plan.unpaid += 1;
        }
    }
    plan
}

/// What the plan lays out, costs and leaves out, for the panel.
pub(in super::super) fn describe(plan: &Plan) -> String {
    let (mut houses, mut walls, mut others, mut military) = (0, 0, 0, true);
    for kind in plan.sites.iter().filter_map(|site| kind_of(site.kind)) {
        if kind == BuildingKind::House {
            houses += 1;
        } else if kind.is_line() || kind.is_gate() {
            walls += 1;
        } else {
            others += 1;
            military &= CHOICES[0].contains(&kind);
        }
    }
    let Stockpile {
        food,
        wood,
        gold,
        stone,
    } = plan.cost;
    let listed = |amounts: &[(u32, &str)], between: &str| {
        let shown = amounts.iter().filter(|(amount, _)| *amount > 0);
        let shown: Vec<_> = shown.map(|(n, name)| format!("{n} {name}")).collect();
        shown.join(between)
    };
    let mut text = if plan.sites.is_empty() {
        "Nothing of this can be built here".to_owned()
    } else {
        let buildings = if military {
            "military buildings"
        } else {
            "buildings"
        };
        let built = [
            (others, buildings),
            (houses, "houses"),
            (walls, "wall pieces"),
        ];
        let price = [
            (food, "food"),
            (wood, "wood"),
            (gold, "gold"),
            (stone, "stone"),
        ];
        format!("{} · {}", listed(&built, " and "), listed(&price, " · "))
    };
    if !plan.blocked.is_empty() {
        text += &format!(" · {} do not fit here", plan.blocked.len());
    }
    if plan.unpaid > 0 {
        text += &format!(" · the stock does not pay for {}", plan.unpaid);
    }
    if plan.later > 0 {
        text += &format!(" · {} wait for a later age", plan.later);
    }
    text += " · R turns the camp";
    text
}

/// Arms one of the game's own camps with `count` buildings and their houses.
pub(crate) fn arm_compound(client: &mut Client, choice: usize, count: usize) {
    let Some(kinds) = CHOICES.get(choice) else {
        return;
    };
    let kinds: Vec<_> = kinds
        .iter()
        .copied()
        .filter(|&kind| enabled(client, kind, 1))
        .collect();
    let most = aoe_core::MAX_CAMP_SITES / 2;
    arm_sites(client, block(&kinds, count.clamp(1, most)));
}

/// Arms a camp the player laid out.
pub(in super::super) fn arm_own(client: &mut Client, index: usize) {
    if let Some(camp) = client.village.camps.0.get(index) {
        arm_sites(client, camp.sites.clone());
    }
}

/// Its first building that can be built stands for the camp wherever one armed
/// building is asked for.
fn arm_sites(client: &mut Client, mut sites: Vec<CampSite>) {
    let players = &client.village.players;
    let player = players.iter().find(|p| p.player == owner(client));
    let Some((age, researched)) = player.map(|p| (p.age, p.researched)) else {
        return;
    };
    if !allows_land_placement(client) {
        return;
    }
    let (completed, all) = (completed(client), sites.len());
    sites.retain(|site| {
        kind_of(site.kind).is_some_and(|kind| {
            building_ui::availability::unlocked(kind, completed, age, researched)
        })
    });
    let Some(first) = sites.first().and_then(|site| kind_of(site.kind)) else {
        return;
    };
    arm_ready(client, first);
    let _ = client.canvas.set_attribute("data-camp", "armed");
    client.village.compound = Some(Compound {
        later: all - sites.len(),
        sites,
    });
}

/// Turns the armed camp by a quarter about its middle.
pub(in super::super) fn turn(client: &mut Client) {
    if let Some(compound) = &mut client.village.compound {
        let camp = aoe_core::Camp {
            sites: std::mem::take(&mut compound.sites),
            ..Default::default()
        };
        compound.sites = camp.turned(shape).sites;
        client.rendered_frame.invalidate();
    }
}

/// Gives ordinary building orders for the camp, one for each building and each
/// run of wall, sharing the selected villagers out over them.
pub(super) fn place(client: &mut Client, at: TileCoord, shift: bool) {
    let orders = camp_orders(&plan(client, at).sites, shape);
    let crew = builders(client);
    if orders.is_empty() || !builder_group_fits(client, crew.len()) {
        return;
    }
    let far = crate::playground::game::strategic::active(client);
    let count = orders.len();
    for (index, order) in orders.into_iter().enumerate() {
        let (gang, first) = gang(crew.len(), count, index);
        client.village.unsent_camp.push_back(Unsent {
            order,
            crew: crew[gang].to_vec(),
            queued: shift || !first,
            far,
        });
    }
    send_some(client, HUMAN_COMMAND_BURST / 2);
    if !client.village.pending_far_builds.is_empty() {
        strategic::submitting();
    }
    if !shift {
        cancel(client);
    }
}

/// Orders of a placed camp sent with each tick: less than the server takes in
/// that time, so that the player's other orders are heard too.
const ORDERS_PER_TICK: usize = 16;

pub(crate) fn send_rest(client: &mut Client) {
    send_some(client, ORDERS_PER_TICK);
}

fn send_some(client: &mut Client, most: usize) {
    for _ in 0..most {
        let Some(next) = client.village.unsent_camp.pop_front() else {
            return;
        };
        let sequence = client.next_sequence;
        let crew = next.crew.len();
        let far = next.far;
        let Some(message) = message(sequence, next) else {
            continue;
        };
        if !send(client, message) {
            client.village.unsent_camp.clear();
            return;
        }
        if far {
            client.village.pending_far_builds.insert(sequence, crew);
        }
    }
}

fn message(sequence: u64, next: Unsent) -> Option<Message> {
    let (builder_ids, queued) = (next.crew, next.queued);
    Some(match next.order {
        CampOrder::Line { kind, from, to } => Message::BuildWallOrder {
            sequence,
            builder_ids,
            kind: kind_of(kind)?,
            from,
            to,
            queued,
        },
        CampOrder::Building(site) if matches!(shape(site.kind)?.piece, CampPiece::Gate(_)) => {
            Message::BuildGateOrder {
                sequence,
                builder_ids,
                kind: kind_of(site.kind)?,
                origin: site.at,
                vertical: site.turned,
                queued,
            }
        }
        CampOrder::Building(site) => Message::BuildOrder {
            sequence,
            builder_ids,
            kind: kind_of(site.kind)?,
            origin: site.at,
            queued,
        },
    })
}

/// The tiles of the walls and gates among `sites`, which join up.
pub(super) fn walls(sites: &[CampSite]) -> BTreeSet<TileCoord> {
    let walls = sites.iter().filter(|site| {
        shape(site.kind).is_some_and(|s| matches!(s.piece, CampPiece::Wall(_) | CampPiece::Gate(_)))
    });
    let mut joined = BTreeSet::new();
    for r in walls.filter_map(footprint) {
        for y in r.min.y..r.max.y {
            joined.extend((r.min.x..r.max.x).map(|x| TileCoord::new(x, y)));
        }
    }
    joined
}

#[cfg(test)]
mod tests;
