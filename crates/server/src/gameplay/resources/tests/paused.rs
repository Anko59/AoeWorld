//! A paused match still tells a viewer every changed resource (#2433): the
//! owner paused, looked at the whole map and saw chopped forest as full.
use super::*;

#[tokio::test]
async fn a_paused_match_sends_what_is_left_of_the_forest() {
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let node = node(&package);
    let service = GameplayService::from_stored_map(
        package,
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    service
        .deplete_resource_persisted(node.id, node.initial_amount)
        .await
        .unwrap();
    let (sender, mut receiver) = tokio::sync::mpsc::channel(32);
    let (id, _) = service.register(None, sender).await;
    service.set_paused(true);
    service.see_everything(id, true).await;
    let region = aoe_core::TileRect::from_xywh(0, 0, 64, 64);
    service.subscribe(id, 1, region, true).await;
    let tick = service.world.read().await.tick();
    service.settle_paused().await;
    let state = resource_message(&mut receiver);
    let gone = state.changes.iter().find(|change| change.id == node.id);
    assert_eq!(gone.map(|change| change.remaining), Some(0));
    assert_eq!(service.world.read().await.tick(), tick);
}
