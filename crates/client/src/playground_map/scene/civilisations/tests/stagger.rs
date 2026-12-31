use super::*;
use crate::unit_visuals::Pose;
use aoe_core::{EntityId, Tick};
use aoe_protocol::{NativeAction, UnitKind, UnitTask};

/// The imported frame of a two second clip with half a second of replay delay.
fn imported(seconds: f64, loops: Option<u32>) -> u16 {
    let clip = NativeAnimation {
        id: 1,
        frames: 20,
        source_frames: 20,
        rows: 16,
        frame_seconds: 0.1,
        replay_seconds: 0.5,
        scale: 1,
    };
    let art = CivilisationArt {
        animations: vec![clip],
        ..Default::default()
    };
    sprite_frame(&art, Some(0), seconds, loops, 0, false, false)
        .unwrap()
        .1
        >> 4
}

#[wasm_bindgen_test]
fn imported_loops_are_out_of_step_and_one_shots_are_not() {
    let first: Vec<_> = (0..25)
        .map(|t| imported(f64::from(t) * 0.1, Some(7)))
        .collect();
    let second: Vec<_> = (0..25)
        .map(|t| imported(f64::from(t) * 0.1, Some(8)))
        .collect();
    assert_ne!(first, second);
    assert_ne!(imported(0.05, Some(7)), imported(0.05, Some(8)));
    for t in 0..25 {
        let seconds = f64::from(t) * 0.1 + 0.05;
        assert_eq!(imported(seconds, Some(7)), imported(seconds, Some(7)));
        assert_eq!(imported(seconds, Some(7)), imported(seconds + 2.5, Some(7)));
        assert_eq!(imported(seconds, None), (t as u16).min(19));
    }
}

/// The stock animation phase of `unit` drawn in `pose`.
fn frame(
    client: &Client,
    unit: &aoe_protocol::GameplayUnitState,
    pose: Pose,
    travelled: f64,
) -> u16 {
    super::super::super::actors::animation_frame(client, unit, pose, travelled) >> 4
}

#[wasm_bindgen_test]
async fn stock_units_of_one_kind_differ_but_release_attacks_together() {
    let scene = super::super::super::review_tests::contact_scene();
    let mut client = super::super::super::review_tests::client(&scene).await;
    let mut first = *client.units.values().next().unwrap();
    first.kind = UnitKind::Archer;
    first.moving = false;
    first.id = EntityId(7);
    let mut second = first;
    second.id = EntityId(8);
    client.last_frame = 50.0;
    assert_ne!(
        frame(&client, &first, Pose::ArcherStand, 0.0),
        frame(&client, &second, Pose::ArcherStand, 0.0)
    );
    let kept = frame(&client, &first, Pose::ArcherStand, 0.0);
    let mut reloaded = super::super::super::review_tests::client(&scene).await;
    reloaded.last_frame = 50.0;
    assert_eq!(frame(&reloaded, &first, Pose::ArcherStand, 0.0), kept);

    first.moving = true;
    second.moving = true;
    assert_ne!(
        frame(&client, &first, Pose::ArcherWalk, 3.0),
        frame(&client, &second, Pose::ArcherWalk, 3.0)
    );

    let release = aoe_assets::catalog::units::release_frame(Pose::ArcherAttack).unwrap();
    let millis = aoe_assets::catalog::units::SPRITES[Pose::ArcherAttack as usize].frame_millis();
    let hz = f64::from(client.config.tick_hz.max(1));
    let delay = ((f64::from(release) * millis).round() * hz / 1000.0).ceil() as u64;
    for unit in [&mut first, &mut second] {
        unit.moving = false;
        unit.task = UnitTask::Attacking;
        unit.native_action = Some(NativeAction::AttackStarted(Tick(100)));
    }
    client.village.tick = 100 + delay;
    for unit in [&first, &second] {
        assert_eq!(
            frame(&client, unit, Pose::ArcherAttack, 0.0),
            u16::from(release)
        );
    }
    client.canvas.remove();
    reloaded.canvas.remove();
}
