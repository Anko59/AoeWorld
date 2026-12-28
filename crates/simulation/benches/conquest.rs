//! One real king kill, with a large intact army and fog enabled. No clock
//! enters the simulation. The probe separates the handover from its tick.
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, PlanningProbe, TileVisibility, UnitKind};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PARTS: [&str; 5] = [
    "combat_surrender",
    "inherit_orders",
    "inherit_owners",
    "inherit_watches",
    "inherit_sight",
];

#[derive(Debug, Default)]
struct Measure([Arc<Mutex<Option<Duration>>>; PARTS.len()]);
struct Timing(Instant, Arc<Mutex<Option<Duration>>>);
impl aoe_map::NavigationSpan for Timing {}
impl Drop for Timing {
    fn drop(&mut self) {
        // Keep the measurement from the tick that defeated the King.
        *self
            .1
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(self.0.elapsed());
    }
}
impl PlanningProbe for Measure {
    fn begin(&self) {}
    fn end(&self) {}
    fn movement_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        let part = PARTS.iter().position(|&part| part == name)?;
        Some(Box::new(Timing(Instant::now(), self.0[part].clone())))
    }
}

fn at(x: i32, y: i32) -> Result<WorldPosition, Box<dyn std::error::Error>> {
    Ok(WorldPosition::from_tile_center(TileCoord::new(x, y))?)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    const PEOPLE: i32 = 100_000;
    let (a, b) = (PlayerId(0), PlayerId(1));
    let mut config = WorldConfig::new(768, 768, Seed(441))?;
    config.tick_hz = 10;
    let mut world = GameWorld::new(config)?;
    world.set_human_seats(&[a, b]);
    world.place_town_center(a, TileCoord::new(15, 15))?;
    let seat = world.place_town_center(b, TileCoord::new(125, 40))?;
    let king = world.spawn_kind(b, UnitKind::King, at(84, 40)?)?;
    let killer = world.spawn_kind(a, UnitKind::Champion, at(83, 40)?)?;
    let first = TileCoord::new(150, 150);
    for i in 0..PEOPLE {
        let p = at(first.x + i % 400, first.y + i / 400)?;
        world.spawn_kind(b, UnitKind::Militia, p)?;
    }
    assert_eq!(world.visibility(a, first), TileVisibility::Unexplored);
    assert_eq!(world.visibility(b, first), TileVisibility::Visible);
    world.issue_attack(a, killer, king)?;
    let probe = Arc::new(Measure::default());
    world.set_planning_probe(probe.clone());
    let tick = loop {
        assert!(world.tick().0 < 600, "king still alive");
        let start = Instant::now();
        world.advance();
        if world.defeated(b) {
            break start.elapsed();
        }
    };
    let mut times = [0; PARTS.len()];
    for (us, part) in times.iter_mut().zip(&probe.0) {
        *us = part
            .lock()
            .map_err(|_| "timing lock poisoned")?
            .ok_or("missing handover stage")?
            .as_micros();
    }
    let [elapsed, orders, owners, watches, sight] = times;
    assert_eq!(world.surrendered_to(b), Some(a));
    assert_eq!(world.building(seat).ok_or("lost seat")?.player, a);
    let army = world
        .units()
        .filter(|u| u.kind == UnitKind::Militia && u.player == a);
    assert_eq!(army.count(), PEOPLE as usize);
    assert_eq!(world.visibility(a, first), TileVisibility::Visible);
    assert_ne!(world.visibility(b, first), TileVisibility::Visible);
    println!(
        "conquest people={PEOPLE} transfer_us={elapsed} tick_us={} tick_budget_us=100000 \
         orders_us={orders} owners_us={owners} watches_us={watches} sight_us={sight}",
        tick.as_micros()
    );
    Ok(())
}
