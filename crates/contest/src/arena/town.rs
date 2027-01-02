//! The buildings a realm starts with.
use super::{
    BoxError,
    deploy::{end, roster},
    ground::Realm,
    scene::{Scene, Side},
    trial::Job,
};
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_simulation::{
    BuildingKind, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, Stockpile,
    civilisation::Catalogue,
};

/// Tiles from a town's middle to its wall.
const WALL: i32 = 9;

pub(super) fn found(
    world: &mut GameWorld,
    scene: &Scene,
    side: &Side,
    realm: &Realm,
    role: usize,
    job: Job,
) -> Result<(), BoxError> {
    let player = PlayerId(role as u16);
    world.stage_expedition(player, 0);
    let [food, wood, gold, stone] = side.stock;
    let frame = scene.ground.frame();
    let end = end(scene, role, job);
    let mut buildings = Vec::new();
    let mut used: Vec<TileRect> = Vec::new();
    let places = std::iter::once(&side.at).chain(&side.towns);
    let middles: Vec<_> = places.map(|&place| frame.at(place, end)).collect();
    for &middle in middles.iter().filter(|_| side.walls) {
        walls(world, player, middle, &mut buildings);
    }
    let houses = houses(world, player, scene, side, realm);
    let sites = middles.iter().flat_map(|&middle| {
        let houses = std::iter::repeat_n(BuildingKind::House, houses);
        let kinds = side.buildings.iter().copied().chain(houses);
        kinds.map(move |kind| (middle, kind))
    });
    let camp = frame.at(side.army.unwrap_or(side.at), end);
    let sites = sites.chain(side.camp.iter().map(|&kind| (camp, kind)));
    for (middle, kind) in sites {
        // Half the town stands behind the middle, away from where the men gather.
        let size = (kind.rules().side, kind.rules().depth);
        let spot = (0..=14)
            .flat_map(|ring| {
                (-ring..=ring).flat_map(move |y| (-ring..=ring).map(move |x| (ring, x, y)))
            })
            .filter(|&(ring, x, y): &(i32, i32, i32)| x.abs().max(y.abs()) == ring)
            .map(|(_, x, y)| {
                let min = TileCoord::new(middle.x + x - size.0 / 2, middle.y + y - size.1 / 2);
                TileRect::new(min, TileCoord::new(min.x + size.0, min.y + size.1))
            })
            .find(|rect| {
                let inside = !side.walls
                    || rect.min.x > middle.x - WALL
                        && rect.max.x <= middle.x + WALL
                        && rect.min.y > middle.y - WALL
                        && rect.max.y <= middle.y + WALL;
                // One free tile between two buildings leaves a street.
                let free = used.iter().all(|u| {
                    u.max.x < rect.min.x
                        || rect.max.x < u.min.x
                        || u.max.y < rect.min.y
                        || rect.max.y < u.min.y
                });
                let ground = (rect.min.y..rect.max.y).all(|y| {
                    (rect.min.x..rect.max.x).all(|x| world.tile_passable(TileCoord::new(x, y)))
                });
                inside && free && ground
            })
            .ok_or_else(|| format!("no room for a {kind:?}"))?;
        used.push(spot);
        buildings.push(StageBuilding {
            player,
            kind,
            footprint: spot,
        });
    }
    let asked = buildings.len();
    let laid = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            age: realm.age,
            stockpile: Stockpile {
                food,
                wood,
                gold,
                stone,
            },
        }],
        buildings,
        units: Vec::new(),
        civilisations: None,
    });
    if laid.buildings_placed != asked {
        return Err(format!("only {} of {asked} buildings stand", laid.buildings_placed).into());
    }
    world.stage_learned(player);
    Ok(())
}

/// Houses for the whole army, its leaders and the men it may still train.
fn houses(world: &GameWorld, player: PlayerId, scene: &Scene, side: &Side, realm: &Realm) -> usize {
    let Some(room) = side.room else { return 0 };
    let men = roster(world, player, side, realm, scene).len();
    let people = (men + 1) * side.captains.max(1) + 1 + room;
    let rules = Catalogue(world.civilisation_rules(player));
    let home = |kind: BuildingKind| {
        let row = rules.buildings().find(|row| row.kind == kind);
        row.map_or(0, |row| usize::from(row.population_support))
    };
    let housed: usize = side.buildings.iter().map(|&kind| home(kind)).sum();
    match home(BuildingKind::House) {
        0 => 0,
        each => people.saturating_sub(housed).div_ceil(each),
    }
}

/// A ring of stone with a gate towards each end of the cut. Trees and water close it elsewhere.
fn walls(world: &GameWorld, player: PlayerId, c: TileCoord, buildings: &mut Vec<StageBuilding>) {
    let clear = |rect: TileRect| {
        (rect.min.y..rect.max.y)
            .all(|y| (rect.min.x..rect.max.x).all(|x| world.tile_passable(TileCoord::new(x, y))))
    };
    let gates = [-WALL, WALL].map(|dx| TileRect::from_xywh(c.x + dx, c.y - 2, 1, 4));
    let gates: Vec<_> = gates.into_iter().filter(|&gate| clear(gate)).collect();
    for &footprint in &gates {
        buildings.push(StageBuilding {
            player,
            kind: BuildingKind::StoneGate,
            footprint,
        });
    }
    for (dx, dy) in (-WALL..=WALL).flat_map(|y| (-WALL..=WALL).map(move |x| (x, y))) {
        let tile = TileRect::from_xywh(c.x + dx, c.y + dy, 1, 1);
        if dx.abs().max(dy.abs()) == WALL
            && clear(tile)
            && !gates.iter().any(|g| g.contains(tile.min))
        {
            buildings.push(StageBuilding {
                player,
                kind: BuildingKind::StoneWall,
                footprint: tile,
            });
        }
    }
}
