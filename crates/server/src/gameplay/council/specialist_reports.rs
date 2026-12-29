use super::*;
pub(super) fn observe(w: &GameWorld, p: PlayerId, list: &mut Vec<view::Place>) {
    use view::Place;
    for kind in [B::Monastery, B::Dock, B::Market] {
        for b in w.player_buildings_of(p, kind).filter(|b| b.is_complete()) {
            let at = TileCoord::new(b.footprint.max.x, b.footprint.min.y);
            list.push(Place {
                name: format!("{kind:?} {}", b.id.0),
                id: b.id,
                at,
                report: format!("{} queued", b.production_queue.len()),
            });
        }
    }
    for (realm, kind, at) in w.allied_trade_positions(p) {
        let n =
            blake3::hash(format!("{realm:?} {kind:?} {at:?}").as_bytes()).to_hex()[..8].to_owned();
        list.push(Place {
            name: format!("Trade post {n} of Realm {}", realm.0),
            id: EntityId(u32::MAX),
            at,
            report: format!("{kind:?}"),
        });
    }
    for (id, pos) in w.ground_relics().filter(|(_, pos)| {
        w.visibility(p, pos.tile_floor()) == aoe_simulation::TileVisibility::Visible
    }) {
        list.push(Place {
            name: format!("Relic {}", id.0),
            id,
            at: pos.tile_floor(),
            report: "visible".into(),
        });
    }
    for u in w.player_units(p).filter(|u| {
        u.hp > 0
            && (u.kind.is_naval()
                || u.kind.is_trader()
                || matches!(u.kind, U::Ranger | U::Monk | U::Abbot | U::Merchant))
    }) {
        let at = u.position.tile_floor();
        let report = if let Some(r) = w.ranger_status(u.id) {
            format!("{} scouts, {} sightings", r.crew, r.sighted)
        } else if let Some(a) = w.abbot_status(u.id) {
            format!("{} monks, {} carrying relics", a.crew, a.carrying)
        } else {
            format!("{:?}, {} of {} HP", u.task, u.hp, u.max_hp)
        };
        list.push(Place {
            name: format!("{:?} {}", u.kind, u.id.0),
            id: u.id,
            at,
            report,
        });
        if matches!(u.kind, U::Ranger | U::Monk) {
            let area = aoe_core::TileRect::from_xywh(at.x - 12, at.y - 12, 25, 25);
            for enemy in w.query(area).0.iter().filter(|e| {
                e.hp > 0
                    && w.diplomatic_stance(p, e.player) == aoe_core::DiplomaticStance::Enemy
                    && w.unit_visible_to(p, e.id)
            }) {
                if !list.iter().any(|r| r.id == enemy.id) {
                    list.push(Place {
                        name: format!("Contact {}", enemy.id.0),
                        id: enemy.id,
                        at: enemy.position.tile_floor(),
                        report: format!("{:?}", enemy.kind),
                    });
                }
            }
        }
    }
}

pub(super) fn events(
    w: &GameWorld,
    p: PlayerId,
    role: &str,
    province_seen: &mut BTreeMap<u64, u64>,
) -> Vec<String> {
    let mut signals = Vec::new();
    match role {
        "HighAdmiral" => {
            if w.player_units(p)
                .any(|u| u.kind.is_naval() && (u.attack_target.is_some() || u.hp < u.max_hp))
            {
                signals.push("Fleet engaged or damaged".into());
            }
        }
        "Spymaster" => {
            let now = w.tick().0;
            // Keep the last sighting even after losing the town and its office.
            for office in w.offices().filter(|o| o.player == p) {
                if let Some(province) = office.territory.province {
                    let seen = province_seen.entry(province).or_insert(now);
                    if w.visibility(p, office.territory.seat)
                        == aoe_simulation::TileVisibility::Visible
                    {
                        *seen = now;
                    }
                }
            }
            for (&province, &last) in province_seen.iter() {
                if now.saturating_sub(last) >= 600 * u64::from(w.config().tick_hz) {
                    signals.push(format!("Province {province} unseen for ten minutes"));
                }
            }
            for (id, report) in w.ranger_cards(p) {
                if report.sighted > 0 {
                    signals.push(format!(
                        "Ranger {} sighted {} enemies",
                        id.0, report.sighted
                    ));
                }
            }
        }
        "HighChaplain" => {
            for (id, pos) in w.ground_relics() {
                if w.visibility(p, pos.tile_floor()) == aoe_simulation::TileVisibility::Visible {
                    signals.push(format!("Relic {} visible", id.0));
                }
            }
            if w.player_units(p)
                .filter(|u| u.hp > 0 && u.hp < u.max_hp && u.kind.may_lead_company())
                .count()
                >= 10
            {
                signals.push("At least ten wounded soldiers".into());
            }
        }
        "MasterOfCoin" => {
            if let Some(e) = w.player_economy(p) {
                let prices = e.market_prices;
                for (name, price) in [
                    ("Wood", prices.wood),
                    ("Food", prices.food),
                    ("Stone", prices.stone),
                ] {
                    if !(70..=130).contains(&price) {
                        signals.push(format!("{name} outside normal price range"));
                    }
                }
            }
        }
        _ => (),
    }
    signals
}
