//! `ai/tests/scaling/test_fortifications.py`, part one: towers at threatened
//! sites, the gate before the walls, and the approach lane. The cases about
//! refused sites and the land budget are in `lanes`.
use std::collections::BTreeSet;

use aoe_sdk::BuildingKind;

use super::{Kingdom, Sent, kingdom};
use crate::context::Context;
use crate::play::fortification::FortificationManager;

use crate::tests::fake::{building, foreign_building};
use crate::view::Tile;

pub fn manager() -> FortificationManager {
    FortificationManager::default()
}

pub fn step(ctx: &mut Context<'_>) {
    manager().step(ctx).expect("the order budget holds");
}

/// `manager.lane(ctx, center)`: no rejected approach points.
pub fn lane(ctx: &mut Context<'_>, center: Tile) -> Option<Tile> {
    manager().lane(ctx, center, &BTreeSet::new())
}

/// `enemy(ctx, tile)`: one known enemy Town Center.
pub fn enemy_at(realm: &mut Kingdom, tile: Tile) {
    realm.world.enemy_buildings = vec![foreign_building(999, BuildingKind::TownCenter, tile)];
}

pub fn enemy_default(realm: &mut Kingdom) {
    enemy_at(realm, (220, 90));
}

/// `exact_sites`: the world answers every site query with the asked tile.
pub fn exact_sites(realm: &mut Kingdom) {
    realm.world.site_fn = Some(Box::new(|_, near, _, _| Some(near)));
}

pub fn home(realm: &Kingdom) -> Tile {
    realm.world.town_center_center()
}

#[test]
fn test_known_enemy_lane_gets_gate_before_walls_and_keeps_its_opening() {
    let mut realm = kingdom(60, 1);
    enemy_default(&mut realm);
    exact_sites(&mut realm);
    let center = home(&realm);
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    // A tower at the lane lets this decision concentrate on the gate.
    let at = lane(&mut ctx, center).expect("a lane");
    ctx.buildings
        .push(building(900, BuildingKind::WatchTower, at));
    step(&mut ctx);
    let gate = tape.orders().builds()[0];
    assert_eq!(gate.0, BuildingKind::StoneGate);
    ctx.buildings.push(building(901, gate.0, gate.1));
    ctx.board.plans.clear();
    ctx.busy.clear();
    ctx.tick += 1200;
    step(&mut ctx);
    let builds = tape.orders().builds();
    let wall = *builds.last().expect("a wall");
    assert_eq!(wall.0, BuildingKind::StoneWall);
    let opening: Vec<Tile> = (0..4).map(|i| (gate.1.0 + i, gate.1.1)).collect();
    assert!(!opening.contains(&wall.1), "{wall:?} in the gate's opening");
    assert_eq!(builds.len(), 2);
}

#[test]
fn test_unexplored_terrain_does_not_masquerade_as_a_chokepoint() {
    let mut realm = kingdom(60, 1);
    enemy_at(&mut realm, (52, 250));
    realm.world.passable_fn = Some(Box::new(|_| None));
    let center = home(&realm);
    let mut ctx = realm.ctx();
    assert_eq!(lane(&mut ctx, center), None);
}
