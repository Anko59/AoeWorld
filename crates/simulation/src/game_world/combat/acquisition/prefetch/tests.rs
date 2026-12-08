use crate::{GameWorld, UnitKind};
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};

/// Two crowds of idle soldiers a few tiles apart: each soldier's first
/// look finds the other side.
fn crowds() -> GameWorld {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(4)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for side in 0..2u16 {
        for n in 0..600 {
            let x = 100 + if side == 0 { -2 - n / 40 } else { 2 + n / 40 };
            let kind = if n % 3 == 0 {
                UnitKind::Archer
            } else {
                UnitKind::ManAtArms
            };
            world
                .spawn_kind(PlayerId(side), kind, at(x, 80 + n % 40))
                .unwrap();
        }
    }
    world
}

fn play(workers: usize) -> (Vec<(u32, u16, i32, i32)>, u64) {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut world = crowds();
            for _ in 0..300 {
                world.advance();
            }
            let units = world
                .units()
                .map(|u| (u.id.0, u.hp, u.position.x, u.position.y))
                .collect();
            (units, world.combat.looks_used)
        })
}

#[test]
fn acquisition_looks_come_from_workers_and_the_game_is_the_same_on_any_count() {
    let (one, used) = play(1);
    let (four, _) = play(4);
    assert!(used > 100, "only {used} looks came from the workers");
    assert_eq!(one, four, "the game differs between 1 and 4 workers");
}
