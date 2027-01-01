//! The AI market price guards: it refuses to sell below
//! `AI_MIN_SELL_PRICE` and to buy above `AI_MAX_BUY_PRICE`.
use aoe_sdk::{Age, BuildingKind, Order, TradeResource};

use super::{eco, play_fresh, with_age};
use crate::tests::fake::{FakeWorld, base, building};
use crate::view::Economy;

fn world(economy: Economy) -> FakeWorld {
    let (units, mut buildings) = base(4);
    buildings.push(building(700, BuildingKind::Market, (54, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(economy);
    world
}

fn market_orders(seat: &crate::tests::fake::Recorder) -> Vec<&Order> {
    seat.orders
        .iter()
        .filter(|o| {
            matches!(
                o,
                Order::MarketBuy { .. } | Order::MarketSell { .. } | Order::MarketTrade { .. }
            )
        })
        .collect()
}

/// A Castle Age economy with only surplus food to sell, at `food_price`.
fn food_surplus(food_price: u16) -> Economy {
    let mut economy = with_age(eco(9_000, 500, 0, 4, 10), Age::Castle, &[]);
    economy.food_price = food_price;
    economy.stone = 0;
    economy
}

#[test]
fn a_bulk_sale_stops_where_its_last_lot_would_fall_below_the_floor() {
    // Each lot lowers the price by MARKET_PRICE_STEP (3): from 56 the lots
    // sell at 56, 53 and 50, and a fourth would sell at 47.
    let (_, seat) = play_fresh(&world(food_surplus(56)));
    let orders = market_orders(&seat);
    assert_eq!(orders.len(), 1);
    assert!(
        matches!(
            orders[0],
            Order::MarketTrade {
                resource: TradeResource::Food,
                buy: false,
                lots: 3,
                ..
            }
        ),
        "expected three lots, got {orders:?}"
    );
}

#[test]
fn market_buy_spends_the_seats_discounted_price() {
    use aoe_simulation::civilisations::{CivilisationPack, imported::Slots};
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    civ.research.get_mut(&15).unwrap().commands = vec![(1, 78, 0, -1, 0.07)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    for gold in [106, 107] {
        let mut economy = with_age(
            eco(0, 0, gold, 4, 10),
            Age::Imperial,
            &[aoe_sdk::Tech::Guilds],
        );
        economy.wood_price = 100;
        let mut w = world(economy);
        w.civilisation = Some(aoe_sdk::rules::Civilisation::from_rules(rules.clone()));
        let mut board = crate::blackboard::Blackboard::default();
        let config = crate::config::Config::default();
        let mut seat = crate::tests::fake::Recorder::default();
        let mut ctx = crate::context::Context::new(&w, &[], &mut board, &config, &mut seat);
        crate::play::market::step(&mut ctx).unwrap();
        assert_eq!(ctx.spent[2], if gold == 107 { 107 } else { 0 });
        assert_eq!(market_orders(&seat).len(), usize::from(gold == 107));
    }
}

#[test]
fn ally_gets_tribute_only_when_the_compiled_fee_leaves_the_reserve_intact() {
    use aoe_sdk::{
        AllianceOffer, DiplomacyEntry, DiplomacyMessage, DiplomacySeat, DiplomacyView,
        DiplomaticStance, PlayerId, ResourceKind, Tech,
    };
    use aoe_simulation::civilisations::{CivilisationPack, imported::Slots};
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    civ.research.get_mut(&15).unwrap().commands = vec![(1, 46, 0, -1, 0.125)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    let ally = PlayerId(1);
    let viewer = PlayerId(0);
    for extra in [112, 113] {
        let bank = crate::config::Config::default().market_gold_reserve + extra;
        let mut w = world(with_age(
            eco(0, 0, bank, 4, 10),
            Age::Imperial,
            &[Tech::Guilds],
        ));
        w.civilisation = Some(aoe_sdk::rules::Civilisation::from_rules(rules.clone()));
        w.diplomacy = Some(DiplomacyView {
            met: vec![ally],
            revision: 1,
            viewer,
            seats: vec![DiplomacySeat {
                player: ally,
                name: None,
                stance: DiplomaticStance::Ally,
                offer: AllianceOffer::None,
                truce_seconds: 0,
            }],
            log: vec![DiplomacyEntry {
                id: 1,
                from: ally,
                to: viewer,
                message: DiplomacyMessage::RequestTribute {
                    resource: ResourceKind::Gold,
                    amount: 100,
                },
            }],
            ..Default::default()
        });
        assert!(play_fresh(&w).1.orders.contains(&Order::DiplomacyMessage {
            player: ally,
            message: DiplomacyMessage::Reply {
                request: 1,
                accepted: extra == 113
            }
        }));
    }
}
