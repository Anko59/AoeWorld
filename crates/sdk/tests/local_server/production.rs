use super::*;
use aoe_sdk::{ProductionKind, Tech, World};
use std::time::Duration;

async fn observe(client: &Client, condition: impl Fn(&World) -> bool) -> World {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let world = client.next_decision().await.unwrap().world;
            if condition(&world) {
                return world;
            }
        }
    })
    .await
    .expect("production state arrived")
}

#[tokio::test]
async fn sdk_queues_training_and_research_and_cancels_by_entry_id() {
    let address = server().await;
    let url = format!("http://{address}");
    let info = start_match(&url, SECRET, &MatchMap::flat(128, 3), &[SlotKind::Human])
        .await
        .unwrap();
    let client = Client::connect(&url, &info.slots[0].token, ConnectOptions::default())
        .await
        .unwrap();
    let world = observe(&client, |world| world.town_center().is_some()).await;
    let building = world.town_center().unwrap().id();
    let gold = world.economy().unwrap().stockpile().gold;

    client.train(building, UnitKind::Villager);
    client.send(Order::Research {
        building,
        tech: Tech::Loom,
    });
    client.train(building, UnitKind::Villager);
    let world = observe(&client, |world| {
        world
            .town_center()
            .is_some_and(|site| site.state.production_queue.len() == 3)
    })
    .await;
    let queued = world;
    let center = queued.town_center().unwrap();
    let queue = center.state.production_queue;
    assert_eq!(queue[0].kind, ProductionKind::Unit(UnitKind::Villager));
    assert_eq!(queue[1].kind, ProductionKind::Technology(Tech::Loom));
    assert_eq!(queue[2].kind, ProductionKind::Unit(UnitKind::Villager));
    client.send(Order::CancelProduction {
        building,
        entry_id: queue[1].id,
        batch: false,
    });
    let world = observe(&client, |world| {
        world
            .town_center()
            .is_some_and(|site| site.state.production_queue.len() == 2)
    })
    .await;
    let center = world.town_center().unwrap();
    assert!(center.state.queued_technologies().next().is_none());
    assert_eq!(world.economy().unwrap().stockpile().gold, gold);
    // A guest may keep the decision that prompted the cancellation.
    assert_eq!(
        queued.building(building).unwrap().state.production_queue,
        queue
    );
    assert_eq!(world.building(building).unwrap(), center);
    assert_eq!(
        world.own_buildings(None).size_hint().0,
        world.my_buildings(None).len()
    );
}
