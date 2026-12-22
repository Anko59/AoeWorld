//! A camera that moves gets what came into view and what left it, not a new
//! snapshot: what the client then holds must be what a snapshot would say.
use super::scenario::{orders, start_with, view_region};
use crate::gameplay::{diplomacy, economy, fanout};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_protocol::{
    DiplomacyView, FogState, GameplayBuildingState, GameplayPlayerState, GameplayServerMessage,
    GameplayUnitState, MoveQueue,
};
use std::collections::BTreeMap;

/// What the browser keeps, by its own rules: a message counts when it is for
/// the view held.
#[derive(Default)]
struct Client {
    revision: u64,
    units: BTreeMap<EntityId, GameplayUnitState>,
    players: BTreeMap<PlayerId, GameplayPlayerState>,
    buildings: BTreeMap<EntityId, GameplayBuildingState>,
    queues: Vec<MoveQueue>,
    diplomacy: Option<DiplomacyView>,
    fog: Option<FogState>,
    moves: usize,
    snapshots: usize,
    came: usize,
    went: usize,
}

impl Client {
    fn apply(&mut self, message: GameplayServerMessage) {
        match message {
            GameplayServerMessage::Snapshot {
                revision,
                units,
                players,
                buildings,
                ..
            } => {
                self.snapshots += 1;
                self.revision = revision;
                self.units = units.into_iter().map(|u| (u.id, u)).collect();
                self.players = players.into_iter().map(|p| (p.player, p)).collect();
                self.buildings = buildings.into_iter().map(|b| (b.id, b)).collect();
                self.queues.clear();
            }
            GameplayServerMessage::ViewMoved {
                revision,
                entered,
                left,
                ..
            } => {
                self.moves += 1;
                self.came += entered.len();
                self.went += left.len();
                assert!(revision > self.revision);
                self.revision = revision;
                for id in left {
                    assert!(self.units.remove(&id).is_some(), "{id:?} was not held");
                }
                for unit in entered {
                    assert!(
                        self.units.insert(unit.id, unit).is_none(),
                        "{unit:?} was held"
                    );
                }
            }
            GameplayServerMessage::Tick {
                revision,
                changed_units,
                removals,
                changed_players,
                changed_buildings,
                building_removals,
                ..
            } => {
                assert_eq!(revision, self.revision, "a tick for a view not held");
                self.units
                    .extend(changed_units.into_iter().map(|u| (u.id, u)));
                self.players
                    .extend(changed_players.into_iter().map(|p| (p.player, p)));
                self.buildings
                    .extend(changed_buildings.into_iter().map(|b| (b.id, b)));
                for id in removals {
                    self.units.remove(&id);
                }
                for id in building_removals {
                    self.buildings.remove(&id);
                }
            }
            GameplayServerMessage::MoveQueues {
                revision, queues, ..
            } if revision == self.revision => self.queues = queues,
            GameplayServerMessage::Diplomacy(view) if view.revision == self.revision => {
                self.diplomacy = Some(view);
            }
            GameplayServerMessage::FogState(state) => {
                assert_eq!(state.revision, self.revision);
                self.fog = Some(state);
            }
            GameplayServerMessage::FogDelta(delta) => {
                assert_eq!(delta.revision, self.revision);
                self.fog = None;
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_moving_camera_holds_what_a_snapshot_would_say() {
    let mut fixture = start_with(true).await;
    let (id, viewer) = (fixture.ids[0], fixture.viewers[0]);
    let home = fixture.placed[0];
    // The limit of ten views a second counts wall time otherwise.
    fixture.service.start_command_clock(id).await;
    {
        // Somebody else's people in sight of home come and go with the camera.
        let mut world = fixture.service.world.write().await;
        let mut placed = 0;
        for at in (0..144).map(|k| TileCoord::new(home.x - 4 + k % 12, home.y - 4 + k / 12)) {
            let at = aoe_core::WorldPosition::from_tile_center(at).unwrap();
            placed += usize::from(placed < 40 && world.spawn_villager(PlayerId(1), at).is_ok());
        }
        assert_eq!(placed, 40);
    }
    let mut client = Client::default();
    let mut revision = 1;
    for tick in 0..240_u32 {
        orders(
            &mut *fixture.service.world.write().await,
            tick,
            &fixture.placed,
        );
        fixture.service.tick().await;
        // Out over the neighbours and back, twice on some ticks.
        for step in 0..[0, 1, 2, 1][tick as usize % 4] {
            revision += 1;
            let out = 3 * (tick as i32 % 120 - 60).abs() + step;
            let base = view_region(TileCoord::new(home.x - out, home.y - out / 2));
            let config = fixture.service.world.read().await.config();
            let region: TileRect = base.clamp(config.width_tiles, config.height_tiles);
            fixture.service.subscribe(id, revision, region, true).await;
            while let Ok(message) = fixture.receivers[0].try_recv() {
                client.apply(message);
            }
        }
        while let Ok(message) = fixture.receivers[0].try_recv() {
            client.apply(message);
        }
        let world = fixture.service.world.read().await;
        let (region, primary) = {
            let sessions = fixture.service.sessions.lock().await;
            let session = &sessions[&id];
            (
                session.subscription.unwrap().region,
                session.primary_unit_id,
            )
        };
        let seen = economy::query_units(&world, region, primary, viewer);
        let want: BTreeMap<_, _> = seen
            .iter()
            .map(|u| (u.id, economy::unit_state(&world, u).for_viewer(viewer)))
            .collect();
        assert_eq!(client.units, want, "units at tick {tick}");
        assert_eq!(
            client.buildings,
            economy::buildings(&world, viewer),
            "buildings at tick {tick}"
        );
        assert_eq!(
            client.players.values().cloned().collect::<Vec<_>>(),
            economy::player(&world, viewer)
                .into_iter()
                .collect::<Vec<_>>(),
            "player at tick {tick}"
        );
        assert_eq!(
            client.queues,
            fanout::move_queues(&world, viewer, seen.iter().map(|u| u.id)),
            "queues at tick {tick}"
        );
        let slots = &fixture.service.slots;
        let scores = diplomacy::scores::Scores::new(&world, slots);
        let mut held = client.diplomacy.clone().unwrap();
        held.revision = 0;
        let mut now = diplomacy::view(&world, slots, viewer, 0, false, Some(&scores)).unwrap();
        // The scoreboard is refreshed on its own beat.
        now.scoreboard.clone_from(&held.scoreboard);
        assert_eq!(held, now, "diplomacy at tick {tick}");
    }
    assert!(client.moves > 200, "{} moves", client.moves);
    assert!(client.snapshots <= 2, "{} snapshots", client.snapshots);
    assert!(
        client.came > 60 && client.went > 60,
        "{} came into view and {} left it",
        client.came,
        client.went
    );
}
