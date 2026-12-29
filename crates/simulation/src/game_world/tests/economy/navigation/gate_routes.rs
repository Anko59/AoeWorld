//! An owner's unit far from its closed gate is routed through it, not around
//! the wall or refused; an enemy stays outside.
use super::*;

/// A closed 11x9 fort at `o` with a horizontal gate in the south side and,
/// when `vertical`, a vertical gate in the east side. Returns the gate ids.
pub(super) fn fort(world: &mut GameWorld, o: TileCoord, vertical: bool) -> Vec<EntityId> {
    fort_kind(
        world,
        o,
        vertical,
        BuildingKind::StoneWall,
        BuildingKind::StoneGate,
    )
}

fn fort_kind(
    world: &mut GameWorld,
    o: TileCoord,
    vertical: bool,
    wall_kind: BuildingKind,
    gate_kind: BuildingKind,
) -> Vec<EntityId> {
    let tile = |x, y| TileCoord::new(o.x + x, o.y + y);
    let wall = |world: &mut GameWorld, at: TileCoord| {
        world
            .insert_building(
                PlayerId(0),
                wall_kind,
                aoe_core::TileRect::from_xywh(at.x, at.y, 1, 1),
                true,
            )
            .unwrap();
    };
    for x in 0..=10 {
        wall(world, tile(x, 0));
        if !(3..7).contains(&x) {
            wall(world, tile(x, 8));
        }
    }
    for y in 1..8 {
        wall(world, tile(0, y));
        if !vertical || !(2..6).contains(&y) {
            wall(world, tile(10, y));
        }
    }
    let mut gates = vec![
        world
            .insert_building(
                PlayerId(0),
                gate_kind,
                aoe_core::TileRect::from_xywh(o.x + 3, o.y + 8, 4, 1),
                true,
            )
            .unwrap(),
    ];
    if vertical {
        gates.push(
            world
                .insert_building(
                    PlayerId(0),
                    gate_kind,
                    aoe_core::TileRect::from_xywh(o.x + 10, o.y + 2, 1, 4),
                    true,
                )
                .unwrap(),
        );
    }
    gates
}

fn walk(world: &mut GameWorld, unit: EntityId, to: TileCoord, ticks: u32) -> TileCoord {
    world
        .issue_move(unit, WorldPosition::from_tile_center(to).unwrap())
        .unwrap();
    for _ in 0..ticks {
        world.advance();
        if world.unit(unit).unwrap().position.tile_floor() == to {
            break;
        }
    }
    world.unit(unit).unwrap().position.tile_floor()
}

fn map_fort_site() -> (GameWorld, TileCoord) {
    let (package, pages, water) = fixture::flat_fixture(false);
    let mut world =
        GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
    world.set_fog_disabled(true);
    let o = (0..64)
        .map(|i| TileCoord::new(40 + (i % 8) * 20, 40 + (i / 8) * 20))
        .find(|o| {
            (-2..34).all(|dy| {
                (-2..34).all(|dx| world.tile_passable(TileCoord::new(o.x + dx, o.y + dy)))
            })
        })
        .expect("an open flat area");
    (world, o)
}

#[path = "gate_admission.rs"]
mod admission;

#[test]
fn a_captain_and_his_companies_march_through_an_initially_closed_owned_gate() {
    let (mut world, _, _) = village();
    let owner = PlayerId(0);
    let gate = fort(&mut world, TileCoord::new(100, 100), false)[0];
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldiers: Vec<_> = (0..6)
        .map(|n| {
            let kind = if n % 2 == 0 {
                UnitKind::Militia
            } else {
                UnitKind::Archer
            };
            world
                .spawn_kind(owner, kind, at(103 + n % 3, 102 + n / 3))
                .unwrap()
        })
        .collect();
    let captain = world
        .spawn_kind(owner, UnitKind::Captain, at(105, 104))
        .unwrap();
    advance(&mut world, 2);
    assert!(!world.building(gate).unwrap().gate_open);
    // A waypoint on the threshold itself must pass owner-specific admission
    // while the bodies still see a closed gate.
    world
        .issue_formation_move(
            owner,
            &[captain],
            aoe_core::Formation::Line,
            at(105, 108),
            false,
            true,
        )
        .unwrap();
    world.captain_player_order(owner, &[captain], Some(at(105, 131)));
    let mut opened = false;
    for _ in 0..1600 {
        world.advance();
        opened |= world.building(gate).unwrap().gate_open;
        if soldiers
            .iter()
            .chain([&captain])
            .all(|&id| world.unit(id).unwrap().position.tile_floor().y > 108)
        {
            break;
        }
    }
    assert!(opened, "the march opens the gate");
    for id in soldiers {
        assert_eq!(world.captain_controller(id), Some(captain));
        assert!(
            world.unit(id).unwrap().position.tile_floor().y > 108,
            "{:?}",
            world.unit(id)
        );
    }
    assert!(world.unit(captain).unwrap().position.tile_floor().y > 108);
}
