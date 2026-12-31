use super::{is_stalled, native_walk_speed, shot_clock, walk_clock};
use aoe_protocol::UnitKind;
use wasm_bindgen_test::wasm_bindgen_test;

// An archer's attack: ten 70 ms frames released at frame 5, reloading
// every 2 s, at 20 ticks a second.
const ANIMATION: (f64, f64) = (700.0, 70.0);
fn clock(shot: Option<u64>, now: f64) -> f64 {
    shot_clock(shot, now, 20.0, 2000.0, ANIMATION, 5)
}

#[wasm_bindgen_test]
fn the_release_frame_plays_on_the_tick_of_every_shot() {
    for k in 0..3 {
        assert_eq!(clock(Some(100), 100.0 + 40.0 * f64::from(k)), 350.0);
    }
}

#[wasm_bindgen_test]
fn the_windup_plays_before_the_next_shot_and_the_rest_after_it() {
    // 350 ms before the second shot the animation starts at its first frame.
    assert_eq!(clock(Some(100), 140.0 - 7.0), 0.0);
    assert_eq!(clock(Some(100), 140.0 - 3.5), 175.0);
    // 345 ms after a shot the animation is at its last frame (frame 9).
    assert!((clock(Some(100), 106.9) - 695.0).abs() < 1e-6);
}

#[wasm_bindgen_test]
fn the_first_frame_is_held_between_swings_before_a_shot_and_after_a_pause() {
    assert_eq!(clock(Some(100), 112.0), 0.0);
    assert_eq!(clock(None, 112.0), 0.0);
    assert_eq!(clock(Some(100), 100.0 + 20.0 * 7.0), 0.0);
    // A shot newer than the clock (clock skew) holds the release frame.
    assert_eq!(clock(Some(100), 99.0), 350.0);
}

#[wasm_bindgen_test]
fn imperial_promotions_use_their_own_pose_and_corpse() {
    use super::{decay_pair, military_poses};
    use aoe_protocol::UnitKind::*;
    for (kind, older) in [
        (TwoHandedSwordsman, LongSwordsman),
        (Champion, TwoHandedSwordsman),
        (Halberdier, Pikeman),
        (Arbalester, Crossbowman),
        (Cavalier, Knight),
        (Paladin, Cavalier),
        (Hussar, LightCavalry),
        (CappedRam, BatteringRam),
        (SiegeRam, CappedRam),
        (Onager, Mangonel),
    ] {
        let poses = military_poses(kind).unwrap();
        let old = military_poses(older).unwrap();
        for action in 0..4 {
            assert_ne!(poses[action], old[action], "{kind:?}, action {action}");
        }
        let (die, decay) = decay_pair(poses[3]).expect("native corpse lifecycle");
        assert_eq!(die, poses[3]);
        assert_ne!(die, decay);
    }
}

#[wasm_bindgen_test]
fn gunpowder_cavalry_and_siege_kinds_draw_distinct_native_poses() {
    use super::{decay_pair, military_poses};
    use aoe_protocol::UnitKind::*;
    let kinds = [
        CavalryArcher,
        HeavyCavalryArcher,
        CamelRider,
        HeavyCamelRider,
        Scorpion,
        HeavyScorpion,
        HandCannoneer,
        BombardCannon,
        Trebuchet,
        TrebuchetUnpacked,
        Petard,
        SiegeOnager,
    ];
    let mut stands = Vec::new();
    for kind in kinds {
        let poses = military_poses(kind).expect("a native pose group");
        let (die, decay) = decay_pair(poses[3]).expect("native corpse lifecycle");
        assert_eq!(die, poses[3], "{kind:?}");
        assert_ne!(die, decay, "{kind:?}");
        stands.push(poses[0] as usize);
    }
    stands.sort_unstable();
    stands.dedup();
    assert_eq!(stands.len(), kinds.len());
}

#[wasm_bindgen_test]
fn steward_uses_the_imported_native_de_king_for_every_pose() {
    use aoe_assets::catalog::units::{Pose, SPRITES};
    use aoe_protocol::UnitKind;
    let poses = super::roster::military_poses(UnitKind::Steward).unwrap();
    assert_eq!(
        poses,
        [
            Pose::KingStand,
            Pose::KingWalk,
            Pose::KingStand,
            Pose::KingDie
        ]
    );
    assert_eq!(super::roster::military_poses(UnitKind::Vassal), Some(poses));
    for pose in poses {
        let source = SPRITES[pose as usize];
        assert!(source.manifest_source().starts_with("de/"));
        assert_eq!(source.rows(), 16);
        assert!(source.selected_frames() > 16);
    }
}

#[wasm_bindgen_test]
fn walk_animation_follows_distance_moved_not_time_or_tick_rate() {
    // A villager covers 0.8 tiles in the second its animation lasts at native speed.
    assert!((walk_clock(UnitKind::Villager, 0.8) - 1000.0).abs() < 1e-9);
    // Half the distance is half the stride; none is none, whatever the time.
    assert!((walk_clock(UnitKind::Villager, 0.4) - 500.0).abs() < 1e-9);
    assert_eq!(walk_clock(UnitKind::Villager, 0.0), 0.0);
    // The same distance gives the same clock at any tick rate (pure in distance),
    // and a horseman strides further per cycle than a foot soldier.
    assert!(walk_clock(UnitKind::Knight, 1.0) < walk_clock(UnitKind::Villager, 1.0));
    // Moving backwards (a corrected position) never rewinds below zero.
    assert_eq!(walk_clock(UnitKind::Villager, -1.0), 0.0);
}

#[wasm_bindgen_test]
fn native_walk_speeds_are_the_simulations_own() {
    for (kind, tiles_per_second) in [
        (UnitKind::Villager, 0.8),
        (UnitKind::Scout, 1.2),
        (UnitKind::FishingShip, 1.26),
    ] {
        assert!(
            (native_walk_speed(kind) - tiles_per_second).abs() < 1e-9,
            "{kind:?}"
        );
    }
    // Every unit kind that can move has a positive speed, so the animation
    // clock is finite; an unpacked Trebuchet cannot move, as in DE.
    for kind in UnitKind::ALL {
        if kind == UnitKind::TrebuchetUnpacked {
            assert_eq!(native_walk_speed(kind), 0.0);
        } else {
            assert!(native_walk_speed(kind) > 0.0, "{kind:?}");
        }
    }
}

#[wasm_bindgen_test]
fn a_unit_under_a_fifth_of_its_stride_counts_as_standing_still() {
    // Over 0.6 s a villager strides 0.48 tiles at its native speed.
    assert!(is_stalled(UnitKind::Villager, 0.0, 0.6));
    assert!(is_stalled(UnitKind::Villager, 0.09, 0.6));
    assert!(!is_stalled(UnitKind::Villager, 0.1, 0.6));
    assert!(!is_stalled(UnitKind::Villager, 0.48, 0.6));
}

use aoe_protocol::UnitTask;

fn villager(task: UnitTask) -> aoe_protocol::GameplayUnitState {
    aoe_protocol::GameplayUnitState {
        id: aoe_core::EntityId(1),
        player: aoe_core::PlayerId(0),
        position: aoe_core::WorldPosition::new(0, 0),
        moving: false,
        planning: false,
        facing: 0,
        kind: aoe_protocol::UnitKind::Villager,
        task,
        carried: None,
        gathering: None,
        hp: 25,
        max_hp: 25,
        attack_target: None,
        last_hit: None,
        death_tick: None,
        hunt_target: None,
        death_hunt: None,
        auto_scout: false,
        can_auto_scout: false,
        sergeant: false,
        cargo: 0,
        native_action: None,
        home_castle: None,
        managed_by: None,
        commanded_by: None,
        command: Default::default(),
        stance: Default::default(),
    }
}

#[wasm_bindgen_test]
fn a_stalled_unit_draws_the_matching_rest_pose() {
    use crate::unit_visuals::{Pose, rest_pose, unit_pose};
    use aoe_protocol::{AnimalKind, AnimalState, AnimalTask};
    let mut unit = villager(UnitTask::Moving);
    unit.moving = true;
    unit.hunt_target = Some(aoe_core::EntityId(9));
    let mut animal = AnimalState {
        id: aoe_core::EntityId(9),
        kind: AnimalKind::Sheep,
        owner: None,
        hp: 7,
        position: aoe_core::WorldPosition::new(0, 0),
        task: AnimalTask::Idle,
        food_remaining: 100,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    };
    assert_eq!(
        rest_pose(unit_pose(&unit, Some(&animal))),
        Pose::ShepherdStand
    );
    animal.kind = AnimalKind::Deer;
    assert_eq!(
        rest_pose(unit_pose(&unit, Some(&animal))),
        Pose::HunterStand
    );
    unit.hunt_target = None;
    unit.task = UnitTask::Attacking;
    assert_eq!(rest_pose(unit_pose(&unit, None)), Pose::VillagerStand);
    unit.kind = aoe_protocol::UnitKind::Militia;
    assert_eq!(rest_pose(unit_pose(&unit, None)), Pose::MilitiaStand);
    unit.kind = aoe_protocol::UnitKind::BatteringRam;
    assert_eq!(rest_pose(unit_pose(&unit, None)), Pose::BatteringRamStand);
    unit.kind = aoe_protocol::UnitKind::Villager;
    unit.task = UnitTask::Returning;
    unit.carried = Some(aoe_protocol::CarriedResource {
        kind: aoe_protocol::ResourceKind::Wood,
        amount: 5,
    });
    assert_eq!(rest_pose(unit_pose(&unit, None)), Pose::CarryWoodIdle);
}

#[wasm_bindgen_test]
fn actor_hit_projection_skips_horizontal_misses_and_preserves_body_and_ground_targets() {
    use std::cell::Cell;
    let queries = Cell::new(0);
    for x in 1000..11_000 {
        assert!(!super::actor_hit_projected(
            Some([10.0, 10.0, 80.0, 80.0]),
            50.0,
            [f64::from(x), 50.0],
            0.25,
            || {
                queries.set(queries.get() + 1);
                [50.0, 90.0]
            },
        ));
    }
    assert_eq!(queries.get(), 0);
    assert!(super::actor_hit_projected(
        Some([10.0, 10.0, 80.0, 80.0]),
        50.0,
        [20.0, 20.0],
        0.25,
        || panic!("sprite hit queried ground")
    ));
    for zoom in [0.16, 0.25, 1.0, 2.0] {
        for foot in [[50.0, 90.0], [-300.0, -500.0], [100.0, 10_000.0]] {
            for bounds in [None, Some([10.0, 10.0, 80.0, 80.0])] {
                for x in [
                    -1000.0,
                    10.0,
                    50.0,
                    80.0,
                    foot[0] - 5.0 * zoom,
                    foot[0] + 5.0 * zoom,
                ] {
                    for y in [-1000.0, 10.0, 50.0, 80.0, foot[1], 10_000.0] {
                        let fallback = [
                            foot[0] - 7.0 * zoom,
                            foot[1] - 30.0 * zoom,
                            foot[0] + 7.0 * zoom,
                            foot[1] + 2.0 * zoom,
                        ];
                        assert_eq!(
                            super::actor_hit_projected(bounds, foot[0], [x, y], zoom, || foot),
                            super::actor_hit(bounds.unwrap_or(fallback), foot, [x, y], zoom)
                        );
                    }
                }
            }
        }
    }
}

#[wasm_bindgen_test]
fn hand_cannoneer_holds_between_full_length_native_shots() {
    use super::{Pose, packed_frame, pose_clock};
    let frame = |tick| {
        let pose = Pose::HandCannoneerAttack;
        let time = pose_clock(
            pose,
            UnitKind::HandCannoneer,
            (Some(100), tick, 20.0),
            999.0,
        );
        packed_frame(pose, 0, time, None, tick, 20) >> 4
    };
    assert_eq!(frame(100.0), 15);
    assert_eq!(frame(106.5), 28);
    assert_eq!(frame(115.0), 0);
    assert_eq!(frame(150.0), 0);
    assert_eq!(frame(169.0), 15);
}

#[wasm_bindgen_test]
fn siege_attack_plays_once_at_the_dat_rate_and_waits_through_reload() {
    use super::{Pose, packed_frame, pose_clock};
    for (kind, pose, frames, duration, release) in [
        (UnitKind::Onager, Pose::OnagerAttack, 60, 1.0, 0),
        (UnitKind::SiegeOnager, Pose::SiegeOnagerAttack, 60, 0.7, 0),
        (UnitKind::Scorpion, Pose::ScorpionAttack, 60, 0.8, 12),
        (
            UnitKind::HeavyScorpion,
            Pose::HeavyScorpionAttack,
            30,
            0.8,
            6,
        ),
    ] {
        for phase in release..frames {
            let tick =
                100.0 + (f64::from(phase - release) + 0.5) * duration * 20.0 / f64::from(frames);
            let clock = pose_clock(pose, kind, (Some(100), tick, 20.0), 0.0);
            assert_eq!(packed_frame(pose, 0, clock, None, tick, 20) >> 4, phase);
        }
        let clock = pose_clock(pose, kind, (Some(100), 126.0, 20.0), 0.0);
        assert_eq!(clock, 0.0, "{kind:?} is still reloading");
    }
}

#[wasm_bindgen_test]
fn native_scorpion_windup_reaches_its_release_cell_on_the_server_tick() {
    use super::{Pose, native_swing_clock, packed_frame};
    let pose = Pose::ScorpionAttack;
    let frame = |elapsed| {
        let clock = native_swing_clock(pose, elapsed, 10.0);
        packed_frame(pose, 0, clock, None, elapsed, 10) >> 4
    };
    assert_eq!(frame(0.0), 0);
    assert_eq!(frame(1.0), 6);
    assert_eq!(frame(2.0), 12);
    assert_eq!(frame(3.0), 19);
    assert_eq!(frame(9.0), 0);
}

#[wasm_bindgen_test]
fn a_hunters_bow_is_loosed_on_the_tick_its_arrow_leaves() {
    use super::{Pose, native_swing_clock, packed_frame, sprites};
    let pose = Pose::HunterAttack;
    let release = aoe_assets::catalog::units::release_frame(pose).unwrap();
    let millis = f64::from(release) * sprites()[pose as usize].frame_millis();
    assert_eq!(millis.round() as u64, aoe_simulation::HUNTER_WINDUP_MILLIS);
    let frame = |elapsed| {
        let clock = native_swing_clock(pose, elapsed, 10.0);
        packed_frame(pose, 0, clock, None, elapsed, 10) >> 4
    };
    assert_eq!(frame(0.0), 0);
    assert_eq!(u64::from(frame(5.0)), u64::from(release));
}

#[wasm_bindgen_test]
fn a_resource_hull_excludes_the_corners_of_its_sprite_rectangle() {
    use super::{resource_hidden, resource_hull_hit};
    let tree = [0.0, 0.0, 100.0, 200.0];
    let foot = [50.0, 190.0];
    assert!(resource_hull_hit(tree, foot, [50.0, 100.0]));
    assert!(resource_hull_hit(tree, foot, [50.0, 40.0]));
    // The trunk base counts, even at and just below the anchor.
    assert!(resource_hull_hit(tree, foot, foot));
    assert!(resource_hull_hit(tree, foot, [60.0, 196.0]));
    for corner in [[2.0, 2.0], [98.0, 2.0], [2.0, 198.0], [98.0, 198.0]] {
        assert!(!resource_hull_hit(tree, foot, corner));
    }
    assert!(!resource_hull_hit(
        [5.0, 5.0, 5.0, 9.0],
        [5.0, 9.0],
        [5.0, 7.0]
    ));
    // Without a gatherer every unit or building takes the click; a gatherer
    // yields only to a building that is nearer than the resource.
    assert!(resource_hidden(false, true, None, 10.0));
    assert!(resource_hidden(false, false, Some(1.0), 10.0));
    assert!(!resource_hidden(false, false, None, 10.0));
    assert!(!resource_hidden(true, false, Some(5.0), 10.0));
    assert!(resource_hidden(true, true, None, 10.0));
    assert!(resource_hidden(true, false, Some(11.0), 10.0));
}

#[wasm_bindgen_test]
fn roster_assigns_poses_to_every_non_worker() {
    for kind in UnitKind::ALL {
        assert_eq!(
            super::roster::public_poses(kind).is_some(),
            !matches!(kind, UnitKind::Villager | UnitKind::FishingShip),
            "{kind:?}"
        );
    }
}

#[wasm_bindgen_test]
fn presentation_has_a_pose_and_never_takes_another_actors_weapon() {
    for kind in UnitKind::CODES {
        assert_eq!(
            super::military_poses(kind).is_some(),
            !matches!(kind, UnitKind::Villager | UnitKind::FishingShip),
            "{kind:?}"
        );
        assert_eq!(super::animation_combat(kind).kind as u16, kind as u16);
    }
}

#[wasm_bindgen_test]
fn animation_speed_comes_from_the_installed_seat() {
    use crate::building_ui::content::replace_seat_rules;
    use aoe_simulation as sim;
    let mut profile = sim::civilisation::CivilisationRules::new(1);
    profile.set_unit(sim::UnitCombat {
        speed_hundredths: Some(125),
        ..*sim::unit_combat(sim::UnitKind::Archer)
    });
    let content = sim::BrowserContent::decode(&sim::browser_content_for(Some(&profile))).unwrap();
    let old = replace_seat_rules(Some(std::sync::Arc::new(content)));
    assert_eq!(native_walk_speed(UnitKind::Archer), 1.25);
    replace_seat_rules(old);
}

#[wasm_bindgen_test]
fn specialists_keep_their_own_figures_through_rest_and_decay() {
    use super::Pose::*;
    for (kind, poses, decay) in [
        (
            UnitKind::Spy,
            [SpyStand, SpyWalk, SpyAttack, SpyDie],
            SpyDecay,
        ),
        (
            UnitKind::Engineer,
            [EngineerStand, EngineerWalk, EngineerWork, EngineerDie],
            EngineerDecay,
        ),
    ] {
        assert_eq!(super::military_poses(kind), Some(poses));
        assert_eq!(super::rest_pose(poses[1]), poses[0]);
        assert_eq!(super::decay_pair(poses[3]), Some((poses[3], decay)));
    }
}

#[wasm_bindgen_test]
fn regional_animals_have_their_own_native_actions_and_decay_clocks() {
    use super::{Pose, animal_pose, lifecycle_pose};
    use aoe_core::{EntityId, PlayerId, Tick, WorldPosition};
    use aoe_protocol::{AnimalKind, AnimalState, AnimalTask};
    let mut animal = AnimalState {
        id: EntityId(9),
        kind: AnimalKind::Goat,
        owner: None,
        hp: 7,
        position: WorldPosition::new(0, 0),
        task: AnimalTask::Idle,
        food_remaining: 100,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    };
    assert_eq!(animal_pose(&animal), Pose::NeutralGoatStand);
    animal.owner = Some(PlayerId(0));
    animal.moving = true;
    assert_eq!(animal_pose(&animal), Pose::GoatWalk);
    animal.owner = None;
    animal.kind = AnimalKind::Tiger;
    animal.task = AnimalTask::Attacking;
    assert_eq!(animal_pose(&animal), Pose::TigerRun);
    animal.moving = false;
    assert_eq!(animal_pose(&animal), Pose::TigerAttack);
    animal.hp = 0;
    assert_eq!(animal_pose(&animal), Pose::TigerDie);
    assert_eq!(
        lifecycle_pose(animal_pose(&animal), Some(Tick(0)), 100, 10),
        Pose::TigerDecay
    );
}
