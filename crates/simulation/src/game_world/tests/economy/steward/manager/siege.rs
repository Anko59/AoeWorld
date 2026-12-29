//! A few raiders that only stand near a Town Center do not lock its villagers
//! inside for good (#2456): a town that outnumbers them well drives them off.
use super::super::*;
use super::{
    active,
    safety::{raider, seconds, sheltered, working},
};
use aoe_core::CombatStance;

/// A town with `raiders` soldiers standing in the open, out of its arrows,
/// once its villagers have taken shelter; the soldiers strike back.
fn besieged(raiders: i32) -> (GameWorld, EntityId, EntityId, Vec<EntityId>) {
    let (mut w, town_center, steward) = active();
    w.set_fog_disabled(true); // the town sees the soldiers wherever they stand
    for i in 0..6 {
        let at = TileCoord::new(100 + i, 92);
        w.spawn_villager(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
    }
    let second = seconds(&w, 1);
    for _ in 0..180 {
        if working(&w, steward).len() >= 6 {
            break;
        }
        advance(&mut w, second);
    }
    let crew = working(&w, steward);
    assert!(crew.len() >= 6, "the town works: {}", crew.len());
    let band: Vec<_> = (0..raiders).map(|i| raider(&mut w, 107, 90 + i)).collect();
    w.issue_stance(PlayerId(1), &band, CombatStance::StandGround)
        .unwrap();
    (w, town_center, steward, band)
}

/// What a failed assertion needs to say: who is where, and what each does.
fn scene(w: &GameWorld, town_center: EntityId, band: &[EntityId]) -> String {
    let sorties = w.counters()["office_sorties"];
    let inside = sheltered(w, town_center);
    let units: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager || band.contains(&u.id))
        .map(|u| (u.kind, u.position.tile_floor(), u.hp, u.task, u.moving))
        .collect();
    format!("{sorties} sorties, {inside} inside, outside {units:?}")
}

/// Runs until the first sortie is out, or fails.
fn sortie(w: &mut GameWorld, town_center: EntityId, band: &[EntityId]) {
    for _ in 0..seconds(w, 120) {
        w.advance();
        if w.counters()["office_sorties"] > 0 {
            return;
        }
    }
    panic!("no sortie: {}", scene(w, town_center, band));
}

#[test]
fn a_sortie_that_meets_reinforcements_goes_back_inside_and_keeps_its_work() {
    let (mut w, town_center, _, mut band) = besieged(1);
    sortie(&mut w, town_center, &band);
    let out: Vec<_> = w.economy.safety.sorties.keys().copied().collect();
    assert!(out.len() >= 4);
    // One of them was a builder a Vassal's works had hired.
    w.economy.safety.sorties.get_mut(&out[0]).unwrap().hired = true;
    band.extend((0..6).map(|i| raider(&mut w, 107, 91 + i)));
    w.issue_stance(PlayerId(1), &band, CombatStance::StandGround)
        .unwrap();
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(w.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for world in [&mut w, &mut restored] {
        let ticks = seconds(world, 60);
        advance(world, ticks);
        for id in &out {
            assert!(
                world.unit(*id).is_none_or(|u| u.hp == 0),
                "left outside: {}",
                scene(world, town_center, &band)
            );
        }
        let inside = world.building(town_center).unwrap().garrison.clone();
        let back: Vec<_> = inside.iter().filter(|g| out.contains(&g.unit.id)).collect();
        assert!(back.len() >= 3, "{} came back", back.len());
        assert!(back.iter().all(|g| g.intent.office));
        assert!(back.iter().any(|g| g.intent.work.is_some()));
        assert!(back.iter().all(|g| g.intent.hired == (g.unit.id == out[0])));
        assert!(world.economy.safety.sorties.is_empty());
    }
    assert_eq!(
        sheltered(&w, town_center),
        sheltered(&restored, town_center)
    );
}
