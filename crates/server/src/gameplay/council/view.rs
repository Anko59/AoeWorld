//! Only a player's own roster and reports. The provider never receives tile positions.
use super::*;
use aoe_core::AlertRole;

pub(super) fn funds(w: &GameWorld, p: PlayerId) -> [u32; 4] {
    w.player_economy(p)
        .map(|state| state.manager_funds())
        .unwrap_or_default()
}

pub(super) fn stock(w: &GameWorld, p: PlayerId) -> [u32; 4] {
    w.player_economy(p)
        .map(|e| {
            let s = e.stockpile;
            [s.food, s.wood, s.gold, s.stone]
        })
        .unwrap_or_default()
}

pub(super) struct Place {
    pub name: String,
    pub id: EntityId,
    pub at: TileCoord,
    pub report: String,
}

pub(super) fn roster(w: &GameWorld, p: PlayerId) -> Vec<Place> {
    let mut list = Vec::new();
    for kind in [
        B::TownCenter,
        B::Castle,
        B::Barracks,
        B::ArcheryRange,
        B::Stable,
        B::Wonder,
    ] {
        for b in w.player_buildings_of(p, kind).filter(|b| b.is_complete()) {
            let at = TileCoord {
                x: b.footprint.max.x,
                y: b.footprint.min.y,
            };
            list.push(Place {
                name: format!("{kind:?} {}", b.id.0),
                id: b.id,
                at,
                report: format!("{} queued", b.production_queue.len()),
            });
            for g in &b.garrison {
                let id = g.unit.id;
                if let Some(card) = w.governor_card(id) {
                    list.push(Place {
                        name: format!("Governor {}", id.0),
                        id,
                        at,
                        report: format!(
                            "Province {}, {} Stewards, {} Vassals, income {:?}",
                            card.province, card.stewards, card.vassals, card.income
                        ),
                    });
                }
            }
        }
    }
    for u in w
        .player_units(p)
        .filter(|u| matches!(u.kind, U::Captain | U::Pioneer) && u.hp > 0)
    {
        let report = w
            .captain_status(u.id)
            .map(|s| {
                format!(
                    "{} soldiers, {:?}, {} queued",
                    s.army_size, s.state, s.queued
                )
            })
            .unwrap_or_default();
        list.push(Place {
            name: format!("{:?} {}", u.kind, u.id.0),
            id: u.id,
            at: u.position.tile_floor(),
            report,
        });
    }
    specialist_reports::observe(w, p, &mut list);
    list
}

fn relevant(role: &str, alert: Option<AlertRole>) -> bool {
    match alert {
        None => true,
        Some(AlertRole::Marshal | AlertRole::General | AlertRole::Captain) => role == "Marshal",
        Some(
            AlertRole::Steward | AlertRole::Governor | AlertRole::Vassal | AlertRole::Chancellor,
        ) => role == "Chancellor",
        Some(AlertRole::Admiral | AlertRole::HighAdmiral) => role == "HighAdmiral",
        Some(AlertRole::Ranger | AlertRole::Spymaster) => role == "Spymaster",
        Some(AlertRole::Abbot | AlertRole::HighChaplain) => role == "HighChaplain",
        Some(AlertRole::Merchant | AlertRole::MasterOfCoin) => role == "MasterOfCoin",
    }
}

impl Seat {
    pub(super) fn event(&mut self, w: &GameWorld, p: PlayerId, role: &str) -> bool {
        if w.tick().0 >= self.sample {
            self.sample = w.tick().0 + 5 * u64::from(w.config().tick_hz);
            let mut signals = specialist_reports::events(w, p, role, &mut self.province_seen);
            if role == "Chancellor" {
                let (mut idle, mut total) = (0u64, 0u64);
                for u in w
                    .player_units(p)
                    .filter(|u| u.kind == U::Villager && u.hp > 0)
                {
                    total += 1;
                    idle += u64::from(u.task == aoe_simulation::UnitTask::Idle);
                }
                if idle * 100 > total * 15 {
                    signals.push("Over 15% of villagers idle".to_owned());
                }
                for (resource, n) in ["food", "wood", "gold", "stone"]
                    .into_iter()
                    .zip(stock(w, p))
                {
                    if n < 50 {
                        signals.push(format!("Low {resource}"));
                    }
                }
            }
            if role == "Marshal" {
                for b in w.player_buildings_of(p, B::TownCenter) {
                    let a = b.footprint.min;
                    let area = aoe_core::TileRect::from_xywh(a.x - 32, a.y - 32, 65, 65);
                    if w.query(area)
                        .0
                        .iter()
                        .filter(|u| {
                            u.hp > 0
                                && u.kind.may_lead_company()
                                && w.diplomatic_stance(p, u.player)
                                    == aoe_core::DiplomaticStance::Enemy
                                && w.unit_visible_to(p, u.id)
                        })
                        .count()
                        >= 3
                    {
                        signals.push(format!("Enemy army near TownCenter {}", b.id.0));
                    }
                }
            }
            let changed = signals.iter().any(|s| !self.signals.contains(s));
            self.signals = signals;
            if changed {
                return true;
            }
        }
        w.hierarchy_alerts(p).is_some_and(|alerts| {
            alerts
                .iter()
                .any(|a| a.id > self.alert && relevant(role, a.role))
        })
    }
    pub(super) fn context(
        &mut self,
        w: &GameWorld,
        p: PlayerId,
        role: &str,
        realm: &Realm,
    ) -> Value {
        // Reuse the last audience report instead of scanning the world on every UI poll.
        let roster = roster(w, p);
        let ranks: &[&str] = match role {
            "Marshal" => &["Captain"],
            "Chancellor" => &["Governor", "Steward", "Vassal"],
            "Spymaster" => &["Ranger"],
            "HighChaplain" => &["Abbot"],
            "HighAdmiral" => &["Admiral"],
            "MasterOfCoin" => &["Merchant"],
            _ => &[],
        };
        self.managers = roster
            .iter()
            .filter(|r| {
                r.name
                    .split_once(' ')
                    .is_some_and(|(rank, _)| ranks.contains(&rank))
            })
            .map(|r| format!("{} {}", r.name, r.report).trim_end().to_owned())
            .collect();
        let mut places: Vec<_> = roster
            .into_iter()
            .map(|r| json!({"name":r.name,"report":r.report,"held":realm.held.contains(&r.id)}))
            .collect();
        let mut reports = Vec::new();
        if let Some(alerts) = w.hierarchy_alerts(p) {
            for a in alerts.iter().rev().filter(|a| relevant(role, a.role)) {
                self.alert = self.alert.max(a.id);
                let name = format!("Report {}", a.id);
                places.push(json!({"name":name,"province":a.place.province}));
                reports.push(json!({"tick":a.tick.0,"place":name,"text":a.text}));
            }
        }
        let messages: Vec<_> = self.inbox.drain(..).collect();
        json!({"realm":{"tick":w.tick().0,"realms":w.players().filter(|r|r.player!=p).map(|r|format!("Realm {}",r.player.0)).collect::<Vec<_>>(),"prices":w.player_economy(p).map(|r|r.market_prices),"stock_food_wood_gold_stone":stock(w,p),"spendable_food_wood_gold_stone":funds(w,p),"share_percent":self.share,"spent":self.spent},
            "events":self.signals,"places":places,"reports":reports,"orders":self.ledger(),"board":realm.board,"notes":self.notes,"history":self.history,"messages":messages})
    }
}
