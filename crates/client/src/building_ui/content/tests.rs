use super::*;
use aoe_core::{PlayerId, Seed, WorldConfig};
use aoe_simulation::{GameWorld, civilisation::CivilisationRules};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::wasm_bindgen_test;

pub(crate) fn fixture_roster(
    owner: PlayerId,
    seats: impl IntoIterator<Item = (PlayerId, CivilisationRules)>,
) -> Arc<NativeBrowserContent> {
    let mut world = GameWorld::new(WorldConfig::new(72, 72, Seed(19)).unwrap()).unwrap();
    for (player, rules) in seats {
        world.set_civilisation_rules(player, rules).unwrap();
    }
    let bytes = world.native_browser_content(owner).unwrap().encode();
    Arc::new(NativeBrowserContent::decode(&bytes).unwrap())
}

#[wasm_bindgen_test]
fn native_static_pose_and_pitch_cells_keep_zero_duration() {
    let mut value = fixture();
    let pose = aoe_assets::catalog::units::Pose::MangonelStand as usize;
    assert_eq!(value["actors"][pose][1], 1);
    assert_eq!(value["actors"][pose][2], 0);
    let (content, _) = decode(&serde_json::to_vec(&value).unwrap()).expect("native static content");
    assert_eq!(content.actors[pose].frame_millis(), 0.0);
    let arrow = &content.actors[aoe_assets::catalog::units::Pose::GalleyArrow as usize];
    assert_eq!(arrow.stride, 11);
    assert_eq!(arrow.frame_millis(), 0.0);
    value["actors"][pose][1] = 2.into();
    assert!(decode(&serde_json::to_vec(&value).unwrap()).is_err());
}

fn fixture() -> serde_json::Value {
    serde_json::json!({
        "rules": aoe_simulation::browser_content(),
        "researchTooltips": aoe_simulation::browser_research_tooltips(),
        "actors": aoe_assets::catalog::units::SPRITES.iter().map(|s|
            [s.id, u32::from(s.stride), u32::from(s.millis), u32::from(s.phases)]
        ).collect::<Vec<_>>()
    })
}

#[wasm_bindgen_test]
fn generated_content_preserves_native_actor_sampling_and_game_rules() {
    let data = serde_json::to_vec(&fixture()).unwrap();
    assert!(
        data.len() <= 32768,
        "startup document is {} bytes",
        data.len()
    );
    let (content, tooltips) = decode(&data).unwrap();
    let tooltips: Array = tooltips.unchecked_into();
    assert_eq!(
        tooltips.length() as usize,
        aoe_protocol::Tech::ALL.len() + 1
    );
    assert_eq!(content.rules.units.len(), aoe_protocol::UnitKind::ALL.len());
    for (actor, source) in content
        .actors
        .iter()
        .zip(aoe_assets::catalog::units::SPRITES)
    {
        assert_eq!(
            (actor.id, actor.stride, actor.millis, actor.phases),
            (source.id, source.stride, source.millis, source.phases)
        );
        assert_eq!(actor.selected_frames(), source.selected_frames());
    }
}

#[wasm_bindgen_test]
fn malformed_runtime_content_is_rejected_before_installation() {
    for bytes in [b"{}".as_slice(), b"{", &[255], &[b' '; 32769]] {
        assert!(decode(bytes).is_err());
    }
    for (section, index, value) in [
        ("rules", 0, serde_json::json!(0)),
        ("researchTooltips", 0, serde_json::json!(" ")),
        ("rules", 1, serde_json::json!(-1)),
        ("rules", 4, serde_json::json!(1.5)),
        ("actors", 0, serde_json::json!([993, 0, 1000, 0])),
        ("actors", 0, serde_json::json!([993, 6, 0, 0])),
        ("actors", 0, serde_json::json!([993, 6, 1000])),
        ("actors", 0, serde_json::json!([993, 255, 1000, 0])),
        ("actors", 0, serde_json::json!([993, 30, 1000, 0])),
        ("actors", 0, serde_json::json!([993, 30, 67, 1])),
        ("actors", 0, serde_json::json!([4500, 255, 17, 30])),
    ] {
        let mut data = fixture();
        data[section][index] = value;
        assert!(decode(&serde_json::to_vec(&data).unwrap()).is_err());
    }
}

#[wasm_bindgen_test]
fn seat_assets_are_published_together_only_for_the_expected_world() {
    let owner = PlayerId(0);
    let profile = CivilisationRules::new(1);
    let rules = aoe_simulation::browser_content_for(Some(&profile))
        .into_iter()
        .flat_map(i32::to_le_bytes)
        .collect::<Vec<_>>();
    let roster = fixture_roster(owner, [(owner, profile)]).encode();
    let seat = (2, 1);
    let previous_key = EXPECTED_SEAT.replace(Some(seat));
    let previous_menu = SEAT.take();
    let previous_roster = NATIVE.take();
    let unexpected: fn() = || panic!("partial or stale seat published");

    install_seat((1, 1), &rules, Some(&roster), unexpected);
    assert_eq!(EXPECTED_SEAT.get(), Some(seat));
    assert!(SEAT.take().is_none() && NATIVE.take().is_none());

    install_seat(seat, &rules, Some(&roster[..roster.len() - 1]), unexpected);
    assert_eq!(EXPECTED_SEAT.get(), None);
    assert!(SEAT.take().is_none() && NATIVE.take().is_none());

    EXPECTED_SEAT.set(Some(seat));
    install_seat(seat, &rules, Some(&roster), || {
        assert!(SEAT.with_borrow(Option::is_some));
        assert!(NATIVE.with_borrow(Option::is_some));
    });
    assert!(SEAT.with_borrow(Option::is_some));
    assert!(NATIVE.with_borrow(Option::is_some));
    clear_civilisation_world(|| {
        assert!(SEAT.with_borrow(Option::is_none));
        assert!(native_roster().is_none());
        assert!(std::ptr::eq(menu_rules().as_ref(), super::rules()));
    });
    assert!(EXPECTED_SEAT.get().is_none());
    install_seat(seat, &rules, Some(&roster), unexpected);
    assert!(SEAT.replace(previous_menu).is_none());
    assert!(NATIVE.replace(previous_roster).is_none());
    EXPECTED_SEAT.set(previous_key);
}
