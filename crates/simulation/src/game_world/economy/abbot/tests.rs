//! The Abbot (#1972): its crew of monks, relic work, attaching to a General, the King's
//! orders, saves and determinism.
use super::*;
use crate::{Age, BuildingKind, EconomyError, GameWorld, Stockpile, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn world() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(57)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w
}

fn advance(w: &mut GameWorld, seconds: u64) {
    for _ in 0..seconds * u64::from(w.config().tick_hz) {
        w.advance();
    }
}

fn monastery(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.insert_building(
        P0,
        BuildingKind::Monastery,
        TileRect::from_xywh(x, y, 3, 3),
        true,
    )
    .unwrap()
}

fn relic(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let id = w.allocate_entity_id().unwrap();
    w.put_ground_relic_for_test(at(x, y), id);
    id
}

fn monks(w: &mut GameWorld, count: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            w.spawn_kind(P0, UnitKind::Monk, at(x + n % 4, y + n / 4))
                .unwrap()
        })
        .collect()
}

fn crew_size(w: &GameWorld, abbot: EntityId) -> u8 {
    w.abbot_status(abbot).unwrap().crew
}

#[test]
fn idle_monks_near_an_abbot_join_its_crew_up_to_ten() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let near = monks(&mut w, 12, 52, 50);
    let far = w.spawn_kind(P0, UnitKind::Monk, at(120, 120)).unwrap();
    let foreign = w.spawn_kind(P1, UnitKind::Monk, at(51, 51)).unwrap();
    advance(&mut w, 3);
    assert_eq!(usize::from(crew_size(&w, abbot)), ABBOT_CREW);
    assert_eq!(w.abbot_of(far), None);
    assert_eq!(w.abbot_of(foreign), None);
    assert_eq!(
        near.iter()
            .filter(|&&m| w.abbot_of(m) == Some(abbot))
            .count(),
        10
    );
    // A second Abbot takes the two left over, never a monk already led.
    let second = w.spawn_kind(P0, UnitKind::Abbot, at(53, 52)).unwrap();
    advance(&mut w, 3);
    assert_eq!(crew_size(&w, second), 2);
    assert_eq!(crew_size(&w, abbot), 10);
}

#[test]
fn the_crew_carries_a_relic_into_a_monastery_it_can_reach() {
    let mut w = world();
    w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    monks(&mut w, 3, 50, 52);
    relic(&mut w, 56, 51);
    let store = monastery(&mut w, 62, 50);
    advance(&mut w, 60);
    assert_eq!(w.monastery_relic_count(store), 1);
    assert_eq!(w.ground_relics().count(), 0);
}

#[test]
fn without_a_monastery_the_crew_leaves_the_relic_where_it_lies() {
    let mut w = world();
    w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let crew = monks(&mut w, 3, 50, 52);
    relic(&mut w, 56, 51);
    advance(&mut w, 40);
    assert_eq!(w.ground_relics().count(), 1);
    assert!(crew.iter().all(|&m| w.carried_relic(m).is_none()));
}

#[test]
fn two_monks_never_chase_one_relic() {
    let mut w = world();
    w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let crew = monks(&mut w, 4, 50, 52);
    relic(&mut w, 58, 51);
    monastery(&mut w, 62, 50);
    advance(&mut w, 4);
    let on_it = crew
        .iter()
        .filter(|&&m| w.relics.orders.contains_key(&m))
        .count();
    assert_eq!(on_it, 1);
}

#[test]
fn an_attached_abbot_follows_its_general_and_the_crew_follows_the_abbot() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(30, 30)).unwrap();
    let crew = monks(&mut w, 4, 31, 31);
    let general = w.spawn_kind(P0, UnitKind::General, at(32, 34)).unwrap();
    advance(&mut w, 3);
    w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(general))
        .unwrap();
    let card = w.abbot_status(abbot).unwrap();
    assert!(card.held_by_king);
    assert_eq!(card.goal, Some(AbbotGoal::General(general)));
    w.issue_move(general, at(80, 70)).unwrap();
    advance(&mut w, 120);
    let tile = |id| w.unit(id).unwrap().position.tile_floor();
    let near = |a: TileCoord, b: TileCoord| (a.x - b.x).abs().max((a.y - b.y).abs()) <= 12;
    assert!(
        near(tile(abbot), tile(general)),
        "{:?} {:?}",
        tile(abbot),
        tile(general)
    );
    assert!(crew.iter().all(|&m| near(tile(m), tile(general))));
    // The General falls: the order is done and the Abbot is its own master again.
    w.issue_delete(P0, &[general]).unwrap();
    advance(&mut w, 3);
    let card = w.abbot_status(abbot).unwrap();
    assert_eq!((card.goal, card.held_by_king), (None, false));
}

#[test]
fn orders_are_checked_and_the_last_one_wins() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let villager = w.spawn_villager(P0, at(51, 50)).unwrap();
    let general = w.spawn_kind(P0, UnitKind::General, at(52, 50)).unwrap();
    let enemy = w.spawn_kind(P1, UnitKind::General, at(60, 50)).unwrap();
    let town = w
        .insert_building(
            P0,
            BuildingKind::TownCenter,
            TileRect::from_xywh(70, 70, 4, 4),
            true,
        )
        .unwrap();
    assert_eq!(
        w.issue_abbot_order(P1, abbot, AbbotOrder::CollectRelics),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_abbot_order(P0, villager, AbbotOrder::CollectRelics),
        Err(EconomyError::UnknownEntity)
    );
    assert_eq!(
        w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(enemy)),
        Err(EconomyError::InvalidTarget)
    );
    assert_eq!(
        w.issue_abbot_order(P0, abbot, AbbotOrder::AttachTown(TileCoord::new(5, 5))),
        Err(EconomyError::InvalidTarget)
    );
    assert_eq!(
        w.issue_abbot_order(P0, abbot, AbbotOrder::AttachTown(TileCoord::new(-1, 5))),
        Err(EconomyError::InvalidTarget)
    );
    let _ = town;
    w.issue_abbot_order(P0, abbot, AbbotOrder::AttachTown(TileCoord::new(71, 71)))
        .unwrap();
    assert_eq!(
        w.abbot_status(abbot).unwrap().goal,
        Some(AbbotGoal::Town(TileCoord::new(71, 71)))
    );
    w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(general))
        .unwrap();
    assert_eq!(
        w.abbot_status(abbot).unwrap().goal,
        Some(AbbotGoal::General(general))
    );
    w.issue_abbot_order(P0, abbot, AbbotOrder::Release).unwrap();
    let card = w.abbot_status(abbot).unwrap();
    assert_eq!((card.goal, card.held_by_king), (None, false));
}

#[test]
fn a_monk_the_player_sends_far_away_leaves_the_crew() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(20, 20)).unwrap();
    let crew = monks(&mut w, 3, 21, 21);
    advance(&mut w, 3);
    assert_eq!(crew_size(&w, abbot), 3);
    w.issue_move(crew[0], at(110, 110)).unwrap();
    advance(&mut w, 250);
    assert_eq!(w.abbot_of(crew[0]), None);
    assert_eq!(w.abbot_status(abbot).unwrap().crew, 2);
}

#[test]
fn the_abbots_death_frees_its_monks() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let crew = monks(&mut w, 3, 51, 51);
    advance(&mut w, 3);
    assert!(crew.iter().all(|&m| w.abbot_of(m) == Some(abbot)));
    w.issue_delete(P0, &[abbot]).unwrap();
    assert!(w.abbot_status(abbot).is_none());
    assert!(crew.iter().all(|&m| w.abbot_of(m).is_none()));
    assert!(w.abbot_cards(P0).is_empty());
}

#[test]
fn a_monastery_trains_an_abbot_in_the_castle_age_for_400_gold() {
    let mut w = world();
    let store = monastery(&mut w, 60, 60);
    w.insert_building(
        P0,
        BuildingKind::TownCenter,
        TileRect::from_xywh(20, 20, 4, 4),
        true,
    )
    .unwrap();
    let player = w.economy.players.get_mut(&P0).unwrap();
    player.age = Age::Feudal;
    player.stockpile = Stockpile {
        food: 0,
        wood: 0,
        gold: 1_000,
        stone: 0,
    };
    assert!(w.issue_train(P0, store, UnitKind::Abbot).is_err());
    w.economy.players.get_mut(&P0).unwrap().age = Age::Castle;
    w.issue_train(P0, store, UnitKind::Abbot).unwrap();
    assert_eq!(w.player_economy(P0).unwrap().stockpile.gold, 600);
    advance(&mut w, 70);
    assert_eq!(w.abbot_cards(P0).len(), 1);
}

#[test]
fn a_saved_order_comes_back_held() {
    let mut w = world();
    let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
    let general = w.spawn_kind(P0, UnitKind::General, at(52, 50)).unwrap();
    w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(general))
        .unwrap();
    advance(&mut w, 2);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let card = restored.abbot_status(abbot).unwrap();
    assert_eq!(card.goal, Some(AbbotGoal::General(general)));
    assert!(card.held_by_king);
}

#[test]
fn decisions_replay_identically_on_one_and_four_workers() {
    fn run(threads: usize) -> Vec<[u8; 32]> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                let abbot = w.spawn_kind(P0, UnitKind::Abbot, at(50, 50)).unwrap();
                monks(&mut w, 6, 51, 52);
                relic(&mut w, 57, 51);
                relic(&mut w, 45, 55);
                monastery(&mut w, 62, 50);
                let general = w.spawn_kind(P0, UnitKind::General, at(40, 40)).unwrap();
                let hashes: Vec<_> = (0..900)
                    .map(|n| {
                        if n == 450 {
                            w.issue_abbot_order(P0, abbot, AbbotOrder::AttachGeneral(general))
                                .unwrap();
                            w.issue_move(general, at(90, 90)).unwrap();
                        }
                        w.advance();
                        w.canonical_hash()
                    })
                    .collect();
                assert!(w.relic_monasteries().map(|(_, count)| count).sum::<u16>() >= 1);
                hashes
            })
    }
    assert_eq!(run(1), run(4));
}
