use super::*;
use aoe_sdk::{DealAction, DealOutcome, DealTerms, DiplomacyMessage, DiplomacyNotice, PlayerId};

async fn update(
    client: &Client,
    test: impl Fn(&aoe_sdk::DiplomacyView) -> bool,
) -> aoe_sdk::DiplomacyView {
    tokio::time::timeout(std::time::Duration::from_secs(12), async {
        loop {
            let d = client.next_decision().await.unwrap();
            if let Some(view) = d.world.diplomacy()
                && test(view)
            {
                return view.clone();
            }
        }
    })
    .await
    .expect("private diplomacy update")
}

#[tokio::test]
async fn the_two_clients_can_withdraw_and_refuse_each_others_offers() {
    let url = format!("http://{}", server().await);
    let info = start_match(
        &url,
        SECRET,
        &MatchMap::flat(500, 3),
        &[SlotKind::Ai, SlotKind::Ai],
    )
    .await
    .unwrap();
    let a = Client::connect(&url, &info.slots[0].token, ConnectOptions::default())
        .await
        .unwrap();
    let b = Client::connect(&url, &info.slots[1].token, ConnectOptions::default())
        .await
        .unwrap();
    a.next_decision().await.unwrap();
    b.next_decision().await.unwrap();
    let first = |action| Order::Deal {
        player: PlayerId(1),
        action,
    };
    let second = |action| Order::Deal {
        player: PlayerId(0),
        action,
    };
    let terms = DealTerms {
        truce_seconds: 600,
        ..Default::default()
    };
    a.send(first(DealAction::Offer(terms.clone())));
    let view = update(&b, |v| !v.offers.is_empty()).await;
    assert_eq!(view.offers[0].terms, terms);
    let offer = view.offers[0].id;
    a.send(first(DealAction::Withdraw { offer }));
    update(&b, |v| v.offers.is_empty()).await;
    b.send(second(DealAction::Offer(terms)));
    let next = update(&a, |v| v.offers.iter().any(|o| o.from == PlayerId(1))).await;
    let id = next.offers[0].id;
    assert_ne!(id, offer);
    a.send(first(DealAction::Refuse { offer: id }));
    let refused = update(&b, |v| {
        v.log.iter().any(|e| {
            matches!(
                e.message,
                DiplomacyMessage::Notice(DiplomacyNotice::Deal {
                    offer,
                    outcome: DealOutcome::Refused
                }) if offer == id
            )
        })
    })
    .await;
    assert!(refused.offers.is_empty());
    assert_eq!(refused.truce_seconds(PlayerId(0)), 0);
    a.shutdown();
    b.shutdown();
}
