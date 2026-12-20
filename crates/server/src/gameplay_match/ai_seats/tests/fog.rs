use super::*;
use crate::gameplay::SlotSetup;
use aoe_core::{Seed, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, UnitKind};
use std::collections::BTreeMap;

fn game_with_scouts(seed: u64) -> GameplayService {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(seed)).unwrap()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let mut slots = Vec::new();
    for (player, home, away) in [(PlayerId(0), 70, 130), (PlayerId(1), 130, 70)] {
        world
            .place_town_center(player, TileCoord::new(home, 100))
            .unwrap();
        world
            .place_town_center(player, TileCoord::new(home, 160))
            .unwrap();
        world
            .spawn_kind(player, UnitKind::Villager, at(home - 5))
            .unwrap();
        let scout = world
            .spawn_kind(player, UnitKind::Scout, at(away - 3))
            .unwrap();
        slots.push(SlotSetup {
            player,
            primary_unit_id: scout,
            human: false,
        });
    }
    world.advance();
    GameplayService::from_world_slots(world, slots, None, None)
}

#[tokio::test]
async fn fuzz_sdk_contacts_against_each_seats_authoritative_fog() {
    // Reproducible stream for both world seeds and movement orders.
    let mut state = 2352_u64;
    let mut draw = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state >> 32
    };
    for _ in 0..3 {
        let seed = draw();
        let game = game_with_scouts(seed);
        let mut seats = Vec::new();
        for slot in game.slot_infos().await {
            let config = AiConfig {
                decision_hz: 20.0,
                ..Default::default()
            };
            let seat = Seat::connect(&game, slot, true, config, false)
                .await
                .unwrap();
            seats.push((slot, seat, BTreeMap::new(), false, false));
        }
        assert_eq!(seats.len(), 2);
        for step in 0..300 {
            game.tick().await;
            for (slot, seat, memory, saw_enemy, lost_contact) in &mut seats {
                let observation = game.ai_seats.take(seat.session).expect("one view per tick");
                seat.feed(Vec::new(), Some(observation));
                let view = seat.mirror.world();
                let player = slot.player;
                {
                    let world = game.world.read().await;
                    assert_eq!(view.tick(), world.tick().0);
                    let context = format!("seed {seed}, step {step}, viewer {player:?}");
                    for unit in world.units() {
                        if !world.unit_visible_to(player, unit.id) {
                            assert!(view.unit(unit.id).is_none(), "{context}: {:?}", unit.id);
                        }
                    }
                    for unit in view.visible_enemies() {
                        assert!(
                            world.unit_visible_to(player, unit.id()),
                            "{context}: {unit:?}"
                        );
                        *saw_enemy = true;
                    }
                    for building in view.known_enemy_buildings() {
                        let id = building.id();
                        if world.building_entity_visible_to(player, id) {
                            memory.insert(id, building.state);
                        } else {
                            // A remembered building may remain, frozen at its last sighting.
                            assert!(!building.visible, "{context}: {id:?}");
                            assert_eq!(memory.get(&id), Some(&building.state), "{context}");
                            *lost_contact = true;
                        }
                    }
                }
                seat.events.clear();
                if step == 0 || (step >= 120 && step % 40 == 0) {
                    let to = if step == 0 {
                        TileCoord::new(90 + (draw() % 20) as i32, 75)
                    } else {
                        TileCoord::new(65 + (draw() % 70) as i32, 83 + (draw() % 35) as i32)
                    };
                    let order = Order::Move {
                        unit: slot.primary_unit_id,
                        to,
                    };
                    dispatch(&game, seat.session, vec![order.message(step + 1).unwrap()]).await;
                }
            }
            game.settle_preparation().await;
        }
        for (slot, _, memory, saw_enemy, lost_contact) in seats {
            assert!(
                saw_enemy && lost_contact && !memory.is_empty(),
                "seed {seed}, {:?}, saw_enemy={saw_enemy}, lost_contact={lost_contact}, buildings={memory:?}",
                slot.player
            );
        }
    }
}
