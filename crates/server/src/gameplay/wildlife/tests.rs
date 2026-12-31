use crate::gameplay::GameplayService;
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::GameplayServerMessage;
use aoe_simulation::{AnimalKind, GameWorld};

#[tokio::test]
async fn leaving_sight_removes_enemy_and_wolf_and_resync_does_not_restore_them() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let scout = world.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    let enemy = world.spawn_unit(PlayerId(1), at(22, 20)).unwrap();
    let wolf = world.spawn_animal(AnimalKind::Wolf, at(22, 21)).unwrap();
    world
        .issue_stance(PlayerId(0), &[scout], aoe_core::CombatStance::NoAttack)
        .unwrap();
    world
        .issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let service = GameplayService::from_world(world, scout, None, None);
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    let (id, _) = service.register(None, tx).await;
    service
        .subscribe(id, 1, TileRect::from_xywh(0, 0, 128, 128), true)
        .await;
    let mut saw_wolf = false;
    while let Ok(m) = rx.try_recv() {
        if let GameplayServerMessage::WildlifeState { animals, .. } = m {
            saw_wolf |= animals.iter().any(|a| a.id == wolf);
        }
    }
    assert!(saw_wolf);
    service.queue_move(id, 1, scout, at(60, 20)).await;
    let mut removed = false;
    let mut hidden_wolf = false;
    for _ in 0..400 {
        service.tick().await;
        while let Ok(m) = rx.try_recv() {
            match m {
                GameplayServerMessage::Tick { removals, .. } => {
                    removed |= removals.contains(&enemy)
                }
                GameplayServerMessage::WildlifeState { animals, .. } => {
                    hidden_wolf |= !animals.iter().any(|a| a.id == wolf)
                }
                _ => {}
            }
        }
    }
    assert!(removed && hidden_wolf);
    service.resync(id, 2).await;
    while let Ok(m) = rx.try_recv() {
        match m {
            GameplayServerMessage::Snapshot { units, .. } => {
                assert!(!units.iter().any(|u| u.id == enemy))
            }
            GameplayServerMessage::WildlifeState { animals, .. } => {
                assert!(!animals.iter().any(|a| a.id == wolf))
            }
            _ => {}
        }
    }
}

#[test]
fn an_archer_supplies_a_launcher_even_for_a_plain_arrow() {
    use aoe_simulation::UnitKind;
    let mut world = GameWorld::new(Default::default()).unwrap();
    world.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 32)).unwrap();
    let owner = PlayerId(0);
    let archer = world.spawn_kind(owner, UnitKind::Archer, at(32)).unwrap();
    let target = world
        .spawn_kind(PlayerId(1), UnitKind::Villager, at(35))
        .unwrap();
    world.issue_attack(owner, archer, target).unwrap();
    for _ in 0..100 {
        world.advance();
        let shots = super::projectiles(&world, TileRect::from_xywh(24, 24, 16, 16), owner);
        if let Some(shot) = shots.first() {
            assert_eq!(shot.attacker, Some(archer));
            assert!(shot.launcher.is_some());
            assert!(!shot.chemistry);
            assert_eq!(shot.kind, aoe_protocol::ProjectileKind::Arrow);
            return;
        }
    }
    panic!("expected an archer volley");
}
