use super::*;
use crate::BuildingKind;
use crate::game_world::tests::water_world;
use aoe_core::{Seed, WorldConfig};

const PLAYER: PlayerId = PlayerId(0);

fn site(id: u32, x: i32, y: i32) -> (EntityId, TileRect) {
    (EntityId(id), TileRect::from_xywh(x, y, 4, 4))
}

/// Every seat measured by a walking field of its own: how ownership was
/// decided before one flood served them all.
fn fields(world: &GameWorld, seats: &[(EntityId, TileRect)]) -> Vec<(EntityId, Field)> {
    seats
        .iter()
        .map(|&(id, origin)| {
            let bounds = Field::bounds(world, origin);
            let key = field::TerrainKey::new(world, PLAYER, origin, bounds);
            (id, Field::new(world, key).unwrap())
        })
        .collect()
}

/// A wall with a gate of the realm's own and a gate of another's, one seat
/// walled in on every side and one on two sides.
fn wall(world: &mut GameWorld) {
    let line = (90..100).chain(104..110).chain(114..140).map(|x| (x, 150));
    // Round the seat at (104, 140): its own footprint stays its own.
    let ring = (103..109)
        .flat_map(|x| [(x, 139), (x, 144)])
        .chain((140..144).flat_map(|y| [(103, y), (108, y)]));
    // North and east of the seat at (120, 100).
    let corner = (119..125)
        .map(|x| (x, 99))
        .chain((100..104).map(|y| (124, y)));
    for (x, y) in line.chain(ring).chain(corner) {
        world
            .insert_building(
                PLAYER,
                BuildingKind::StoneWall,
                TileRect::from_xywh(x, y, 1, 1),
                true,
            )
            .unwrap();
    }
    for (owner, x) in [(PLAYER, 100), (PlayerId(1), 110)] {
        world
            .insert_building(
                owner,
                BuildingKind::StoneGate,
                TileRect::from_xywh(x, 150, 4, 1),
                true,
            )
            .unwrap();
    }
}

#[test]
fn one_flood_gives_what_a_walking_field_for_each_seat_gave() {
    // Water between the first two seats, open to the south.
    let wet = water_world(|x, y| (108..=110).contains(&x) && y <= 130);
    let dry = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let seats = [
        site(7, 100, 100),
        site(3, 120, 100),
        site(9, 104, 140),
        site(5, 0, 0),
        site(11, 160, 180),
        site(2, 180, 180),
    ];
    let targets: BTreeSet<_> = (0..240)
        .flat_map(|y| (0..240).map(move |x| TileCoord::new(x, y)))
        .collect();
    for mut world in [wet, dry] {
        let open = assert_as_by_fields(&world, &seats, &targets);
        wall(&mut world);
        let walled = assert_as_by_fields(&world, &seats, &targets);
        assert_ne!(walled, open, "the wall changes some walks");
    }
}

/// The flood against a field for each seat, on a seventh of the tiles, the
/// column the last two seats share and the walled-in seat. Both ties and unreached tiles must occur.
fn assert_as_by_fields(
    world: &GameWorld,
    seats: &[(EntityId, TileRect)],
    targets: &BTreeSet<TileCoord>,
) -> BTreeMap<TileCoord, Claim> {
    let (claims, _) = near::claims(&Ground::new(world, PLAYER), seats, targets);
    let fields = fields(world, seats);
    let (mut ties, mut unreached) = (0, 0);
    for &tile in targets.iter().filter(|t| {
        t.x == 172 || (3 * t.x + t.y) % 7 == 0 || TileRect::from_xywh(102, 138, 8, 8).contains(**t)
    }) {
        let mut all: Vec<Claim> = fields
            .iter()
            .filter_map(|(id, field)| Some((u32::from(field.cost(tile)?), *id)))
            .collect();
        all.sort_unstable();
        assert_eq!(claims.get(&tile), all.first(), "{tile:?}");
        ties += u32::from(all.len() > 1 && all[0].0 == all[1].0);
        unreached += u32::from(all.is_empty());
    }
    assert!(ties > 0 && unreached > 0, "{ties} ties, {unreached}");
    claims
}

#[test]
fn neighbouring_seats_share_the_flooded_ground() {
    let world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let seats: Vec<_> = (0..8)
        .map(|n| site(n + 1, 100 + 2 * n as i32, 100))
        .collect();
    let targets: BTreeSet<_> = (60..180)
        .flat_map(|y| (60..180).map(move |x| TileCoord::new(x, y)))
        .collect();
    let ground = Ground::new(&world, PLAYER);
    let one = near::claims(&ground, &seats[..1], &targets).1;
    let all = near::claims(&ground, &seats, &targets).1;
    // A field for each seat expanded eight times the tiles of one.
    assert!(all < 2 * one, "{all} tiles for eight seats, {one} for one");
}
