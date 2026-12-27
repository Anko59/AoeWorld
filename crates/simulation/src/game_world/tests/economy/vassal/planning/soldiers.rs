//! A Vassal's idle soldiers around one of its sites do not keep the builder out: they step aside
//! for the one who needs their place, as any idle friend does, and keep their posts (#721, #2632).
use super::*;

/// Soldiers in a row stand closer than a villager is wide, so a full ring has no way through.
const PER_SIDE: [i32; 2] = [5, 7];

fn tile_at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn ring(tower: TileRect, out: usize) -> Vec<WorldPosition> {
    let tile = tile_at(1, 0).x - tile_at(0, 0).x;
    let first = WorldPosition::from_tile_center(tower.min).unwrap();
    let (x, y) = (first.x + tile / 2, first.y + tile / 2);
    // On the tiles a builder works from, and just outside them.
    let half = tile + [tile / 2, tile * 11 / 10][out];
    let count = PER_SIDE[out];
    (0..count)
        .map(|i| 2 * half * i / count - half)
        .flat_map(|along| {
            [
                WorldPosition::new(x + along, y - half),
                WorldPosition::new(x + half, y + along),
                WorldPosition::new(x - along, y + half),
                WorldPosition::new(x - half, y - along),
            ]
        })
        .collect()
}

fn advance(w: &mut GameWorld, ticks: u32) {
    for _ in 0..ticks {
        w.advance();
    }
}

/// A Castle with its Vassal inside, no other unit and nothing to spend but on one tower.
fn garrisoned_domain() -> (GameWorld, EntityId, PlayerId) {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.place_town_center(player, TileCoord::new(64, 64)).unwrap();
    let p = w.economy.players.get_mut(&player).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let around = TileRect::from_xywh(90, 90, 4, 4);
    let castle = w
        .insert_building(player, BuildingKind::Castle, around, true)
        .unwrap();
    let v = w
        .spawn_kind(player, UnitKind::Vassal, tile_at(89, 92))
        .unwrap();
    w.issue_garrison(player, v, castle).unwrap();
    w.remove_animals(crate::AnimalKind::Wolf);
    advance(&mut w, 2);
    (w, v, player)
}

/// Ticks until one villager has built a tower of the Vassal's plan with these rings of idle
/// soldiers around it, and the tiles the farthest soldier ends from its post.
fn tower_built(rings: &[usize]) -> (Option<u32>, i32) {
    let (mut w, v, player) = garrisoned_domain();
    let full = w.economy.players[&player].stockpile;
    w.economy.players.get_mut(&player).unwrap().stockpile = Stockpile::default();
    let site = (0..400)
        .find_map(|_| {
            advance(&mut w, 20);
            let d = &w.economy.vassals.domains[&v];
            let site = d.plan.iter().find(|s| s.kind == BuildingKind::WatchTower);
            site.copied().filter(|_| !w.vassal_planning_pending(v))
        })
        .expect("the Vassal plans a tower");
    assert!(w.buildings().all(|b| b.player != player || b.is_complete()));
    w.economy.players.get_mut(&player).unwrap().stockpile = full;
    // A site is only founded where some villager can walk to it.
    let outside = tile_at(site.tile.x, site.tile.y + 7);
    let founder = w.spawn_villager(player, outside).unwrap();
    let tower = w
        .issue_build(player, &[], site.kind, site.tile, false)
        .unwrap();
    w.queue_foundations(&[tower], Some(v));
    w.remove_unit(founder);
    w.economy.players.get_mut(&player).unwrap().stockpile = Stockpile::default();
    let footprint = w.building(tower).unwrap().footprint;
    let posts: Vec<_> = rings
        .iter()
        .flat_map(|&out| ring(footprint, out))
        .map(|at| (w.spawn_militia(player, at).unwrap(), at))
        .collect();
    // The Vassal takes the soldiers on before the builder comes.
    advance(&mut w, 100);
    let taken = w.economy.vassals.domains[&v].soldiers.len();
    assert_eq!(taken, posts.len().min(crate::VASSAL_LIMIT));
    w.spawn_villager(player, outside).unwrap();
    let built = (1..=8_000).find(|_| {
        w.advance();
        w.building(tower).unwrap().is_complete()
    });
    advance(&mut w, 600);
    let tile = tile_at(1, 0).x - tile_at(0, 0).x;
    let moved = posts
        .iter()
        .filter_map(|&(id, at)| {
            let now = w.unit(id)?.position;
            Some((now.x - at.x).abs().max((now.y - at.y).abs()) / tile)
        })
        .max()
        .unwrap_or(0);
    (built, moved)
}

#[test]
fn idle_soldiers_around_a_vassals_tower_let_its_builder_in() {
    let (alone, _) = tower_built(&[]);
    let alone = alone.expect("a builder alone finishes the tower");
    for rings in [&[0][..], &[1], &[0, 1]] {
        let (built, moved) = tower_built(rings);
        let built = built.unwrap_or_else(|| panic!("rings {rings:?} keep the builder out"));
        assert!(built <= alone + 100, "rings {rings:?}: {built} for {alone}");
        assert_eq!(moved, 0, "rings {rings:?}: a soldier left its post");
    }
}
