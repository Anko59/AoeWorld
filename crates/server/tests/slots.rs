//! Several controllers on one world: each owns exactly its player's units and
//! sees only what its own fog allows.
use aoe_core::{PlayerId, TileCoord, TileRect, WorldPosition};
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use aoe_protocol::{
    CommandResult, GameplayServerMessage, GameplayUnitState, ResumeToken, UnitKind,
};
use aoe_server::GameplayService;
use tokio::sync::mpsc;

type Rx = mpsc::Receiver<GameplayServerMessage>;

fn match_service(humans: &[bool]) -> GameplayService {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).unwrap(),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).unwrap();
    GameplayService::from_match(package, None, humans, &|| false).unwrap()
}

fn drain(rx: &mut Rx) -> Vec<GameplayServerMessage> {
    let mut messages = Vec::new();
    while let Ok(message) = rx.try_recv() {
        messages.push(message);
    }
    messages
}

struct Seat {
    id: u64,
    rx: Rx,
    units: Vec<GameplayUnitState>,
}

async fn seat(service: &GameplayService, token: ResumeToken) -> Seat {
    let (tx, mut rx) = mpsc::channel(256);
    let (id, welcome) = service.join_slot(token, tx).await.unwrap();
    assert!(matches!(welcome, GameplayServerMessage::Welcome { .. }));
    service
        .subscribe(
            id,
            1,
            TileRect::new(TileCoord::new(0, 0), TileCoord::new(500, 500)),
            true,
        )
        .await;
    let messages = drain(&mut rx);
    let units = messages
        .iter()
        .find_map(|message| match message {
            GameplayServerMessage::Snapshot { units, .. } => Some(units.clone()),
            _ => None,
        })
        .expect("snapshot");
    Seat { id, rx, units }
}

#[tokio::test]
async fn join_requires_the_exact_token_and_never_lobby_joins() {
    let service = match_service(&[true, false]);
    let infos = service.slot_infos().await;
    let (tx, _rx) = mpsc::channel(8);
    let mut wrong = infos[1].token;
    wrong.0[0] ^= 1;
    assert!(service.join_slot(wrong, tx).await.is_err());
    // A plain Hello takes the human seat, however many pages ask; the AI seat
    // is reachable only through its own token.
    let (tx, _rx) = mpsc::channel(8);
    let (_, welcome) = service.register(None, tx).await;
    assert!(matches!(
        welcome,
        GameplayServerMessage::Welcome { primary_unit_id, .. }
            if primary_unit_id == infos[0].primary_unit_id
    ));
    let (tx, _rx) = mpsc::channel(8);
    let (_, welcome) = service.register(None, tx).await;
    assert!(matches!(
        welcome,
        GameplayServerMessage::Welcome { primary_unit_id, resume_token, .. }
            if primary_unit_id == infos[0].primary_unit_id && resume_token == infos[0].token
    ));
}

#[tokio::test]
async fn rejoining_with_the_token_leaves_the_old_connection_to_end_on_its_own() {
    let service = match_service(&[false, false]);
    let infos = service.slot_infos().await;
    let mut first = seat(&service, infos[0].token).await;
    let second = seat(&service, infos[0].token).await;
    assert_eq!(second.units.len(), 4);
    drop(second);
    // Both connections hold the seat: the old one is not cut off.
    assert!(!matches!(
        first.rx.try_recv(),
        Err(mpsc::error::TryRecvError::Disconnected)
    ));
    service.disconnect(first.id).await;
}

#[tokio::test]
async fn ai_slots_do_not_authorize_server_administration() {
    let service = match_service(&[true, false]);
    let infos = service.slot_infos().await;
    let (tx, _rx) = mpsc::channel(8);
    service.register(Some(infos[0].token), tx).await;
    let (tx, _rx) = mpsc::channel(8);
    service.join_slot(infos[1].token, tx).await.unwrap();
    assert!(service.is_human_token(infos[0].token));
    assert!(!service.is_human_token(infos[1].token));
}
