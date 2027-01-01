use super::*;
use aoe_protocol::GameplayServerMessage;
use web_sys::{Event, MessageEvent};

#[path = "network/tests.rs"]
#[cfg(test)]
mod tests;

#[path = "network/alerts.rs"]
pub(super) mod alerts;
#[path = "network/lifecycle.rs"]
mod lifecycle;
#[path = "network/sightings.rs"]
mod sightings;
use lifecycle::{change_buildings, clear_world, reconnect, record_shots};
#[cfg(test)]
pub(super) use lifecycle::{merge_buildings, removed_buildings};

pub(super) struct ConnectionCallbacks {
    socket: WebSocket,
    _onopen: Closure<dyn FnMut(Event)>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onclose: Closure<dyn FnMut(Event)>,
}

impl Drop for ConnectionCallbacks {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

fn incoming_bytes(data: &JsValue) -> Result<Vec<u8>, &'static str> {
    let buffer = data
        .dyn_ref::<js_sys::ArrayBuffer>()
        .ok_or("non-binary game frame; reconnect required")?;
    if buffer.byte_length() as usize > aoe_protocol::GAMEPLAY_MAX_MESSAGE {
        return Err("protocol frame too large; reconnect required");
    }
    Ok(js_sys::Uint8Array::new(buffer).to_vec())
}

fn send_bytes(socket: &WebSocket, bytes: &[u8]) -> Result<(), &'static str> {
    const BUDGET: usize = 1024 * 1024;
    if (socket.buffered_amount() as usize).saturating_add(bytes.len()) > BUDGET {
        let _ = socket.close();
        return Err("connection stalled; reconnect required");
    }
    if socket.ready_state() != WebSocket::OPEN {
        return Err("connection closed; reconnect required");
    }
    socket
        .send_with_u8_array(bytes)
        .map_err(|_| "send failed; reconnect required")
}

pub(super) fn send(client: &mut Client, bytes: &[u8]) -> bool {
    let Some(socket) = client.socket.clone() else {
        return false;
    };
    match send_bytes(&socket, bytes) {
        Ok(()) => true,
        Err(message) => {
            reconnect(client, message);
            false
        }
    }
}

pub(super) fn connect(shared: Rc<RefCell<Client>>) -> Result<(), JsValue> {
    let location = shared
        .borrow()
        .document
        .location()
        .ok_or("No document location")?;
    let scheme = if location.protocol()? == "https:" {
        "wss"
    } else {
        "ws"
    };
    let socket = WebSocket::new(&format!("{scheme}://{}/game/ws", location.host()?))?;
    socket.set_binary_type(web_sys::BinaryType::Arraybuffer);
    let id = {
        let mut client = shared.borrow_mut();
        client.connection_callbacks.take();
        client.connection_id = client.connection_id.saturating_add(1);
        if let Some(old) = client.socket.replace(socket.clone()) {
            let _ = old.close();
        }
        client.status = "connecting".to_owned();
        lifecycle::set_controller_ready(&client, false);
        client.order_feedback.clear();
        client.village.pending_training.clear();
        village::construction::strategic::connection_reset(&mut client);
        subscription::reset(&mut client);
        client.connection_id
    };
    let opened = Rc::downgrade(&shared);
    let onopen = Closure::<dyn FnMut(Event)>::new(move |_| {
        let Some(opened) = opened.upgrade() else {
            return;
        };
        let client = &mut *opened.borrow_mut();
        if client.connection_id != id {
            return;
        }
        client.status = "negotiating".to_owned();
        let hello = super::everything::hello(client);
        if let Ok(bytes) = encode_gameplay_client(&hello) {
            let _ = send(client, &bytes);
        }
    });
    socket.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    let received = Rc::downgrade(&shared);
    let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let Some(received) = received.upgrade() else {
            return;
        };
        let mut client = received.borrow_mut();
        if client.connection_id != id {
            return;
        }
        let _decode = super::perf::decode();
        let bytes = match incoming_bytes(&event.data()) {
            Ok(bytes) => bytes,
            Err(message) => {
                reconnect(&mut client, message);
                return;
            }
        };
        let message = super::perf::decode_message(&bytes);
        match message {
            Ok(GameplayServerMessage::Welcome {
                world_id,
                width_tiles,
                height_tiles,
                map_content_hash,
                primary_unit_id,
                resume_token,
                tick_hz,
                ..
            }) => {
                let map_changed = client.map_content_hash != map_content_hash;
                client.config.width_tiles = width_tiles;
                client.config.height_tiles = height_tiles;
                client.config.tick_hz = tick_hz;
                if !client.surface_fixture {
                    client.map_content_hash = map_content_hash;
                }
                let held = controls::groups::held(&client, (world_id, primary_unit_id));
                controls::map_changed(map_content_hash, held.is_some());
                if map_changed && !client.surface_fixture {
                    client.camera.center =
                        [f64::from(width_tiles) / 2.0, f64::from(height_tiles) / 2.0];
                    client.camera.focus_elevation_meters = 0.0;
                    client.focus_map_hash = None;
                }
                let focused = client.village.focused && !map_changed;
                sightings::welcome(&mut client, (world_id, primary_unit_id));
                client.village.groups_held = held;
                controls::navigation::navigation_alerts_world(&format!("{world_id:?}"));
                crate::building_ui::content::load_seat(
                    world_id,
                    primary_unit_id.0,
                    super::village::building_panel::refresh_catalog,
                );
                client.village.focused = focused;
                mark_town_focused(&client);
                client.primary = Some(primary_unit_id);
                if !client.watching.spectator {
                    client.token = Some(resume_token);
                    storage::save_token(Some(resume_token));
                }
                lifecycle::set_controller_ready(&client, true);
                client.status = "connected".to_owned();
                // Clear connection errors on Welcome and order errors on the next order.
                client.last_error = None;
                resize(&mut client);
                capture::world_received(&mut client, map_changed);
                super::everything::resume(&mut client);
                subscribe(&mut client);
            }
            Ok(GameplayServerMessage::Minimap {
                units,
                buildings,
                forces,
            }) => {
                client.village.forces = forces;
                client.village.forces_due.set(true);
                village::presentation::minimap(&client, units, buildings);
            }
            Ok(GameplayServerMessage::Holdings {
                revision,
                tick,
                shapes,
                cell,
            }) => {
                if revision == client.revision && tick.0 >= client.village.tick {
                    client.village.areas_due |= client.village.holdings != shapes;
                    client.village.holdings = shapes;
                    client.village.holdings_cell = cell;
                }
            }
            Ok(GameplayServerMessage::OfficeZone {
                office,
                start,
                complete,
                chunks,
                ..
            }) => {
                village::steward::receive_zone(&mut client, office, start, complete, chunks);
            }
            Ok(GameplayServerMessage::MoveQueues {
                revision,
                tick,
                queues,
            }) => {
                if revision == client.revision && tick.0 >= client.village.tick {
                    client.village.move_queues = queues;
                }
            }
            Ok(GameplayServerMessage::Snapshot {
                revision,
                tick,
                units,
                players,
                buildings,
            }) if revision >= client.revision => {
                #[cfg(feature = "frame-bench")]
                let _apply = perf::Scope::new(46);
                // Named first: ticks for this view count from here on.
                client.revision = revision;
                if !client.presentation.receive(tick.0, now()) {
                    return;
                }
                client.capture.snapshot_revision = Some(revision);
                let mut resident = BTreeMap::new();
                for unit in units {
                    resident.insert(unit.id, unit);
                }
                let Client {
                    units,
                    presentation,
                    ..
                } = &mut *client;
                for id in units.keys() {
                    if !resident.contains_key(id) {
                        presentation.remove(*id);
                    }
                }
                for unit in resident.values() {
                    presentation.remember(units.get(&unit.id), unit, tick.0);
                }
                client.units = resident;
                subscription::received(&mut client, revision);
                client.village.move_queues.clear();
                client.village.players = players;
                client.village.idle_villagers.clear();
                client.village.idle_military.clear();
                let (owner, mine) = (village::owner(&client), village::mine(&client));
                let Client { units, village, .. } = &mut *client;
                for unit in units.values() {
                    village.remember_idle(mine, unit);
                    village.remember_prey(owner, unit);
                }
                client.village.rubble.retain(|(_, life)| life.end > tick.0);
                map::scene::replace_buildings(&mut client, buildings);
                controls::groups::returned(&mut client);
                client.village.tick = tick.0;
                client.village.pending_training.observe(tick.0);
                if !client.village.focused {
                    client.village.focused = true;
                    if !(capture::current().has_camera() || client.watching.following()) {
                        village::orders::focus_town_center(&mut client, false);
                    }
                    mark_town_focused(&client);
                }
                let Client {
                    units,
                    selected,
                    village,
                    ..
                } = &mut *client;
                selected.units.retain(|id| {
                    units.contains_key(id)
                        || village.animals.iter().any(|a| a.id == *id)
                        || village.knows_ground_relic(*id)
                });
            }
            Ok(GameplayServerMessage::Snapshot { .. }) => {}
            Ok(GameplayServerMessage::ViewMoved {
                revision,
                tick,
                entered,
                left,
            }) => lifecycle::move_view(&mut client, revision, tick.0, &entered, left),
            Ok(GameplayServerMessage::Tick {
                revision,
                tick,
                changed_units,
                removals,
                changed_players,
                changed_buildings,
                building_removals,
            }) if revision == client.revision => {
                if !client.presentation.receive(tick.0, now()) {
                    return;
                }
                alerts::tell(
                    &client,
                    tick.0,
                    &changed_units,
                    &changed_buildings,
                    &building_removals,
                );
                client.village.tick = tick.0;
                client.village.pending_training.observe(tick.0);
                village::construction::compound::send_rest(&mut client);
                for player in changed_players {
                    client.village.players.retain(|p| p.player != player.player);
                    client.village.players.push(player);
                }

                client.village.rubble.retain(|(_, life)| life.end > tick.0);
                if !changed_buildings.is_empty() || !building_removals.is_empty() {
                    if !change_buildings(&mut client, changed_buildings, &building_removals, tick.0)
                    {
                        reconnect(&mut client, "protocol error; reconnect required");
                        return;
                    }
                }
                lifecycle::replace_units(&mut client, tick.0, &changed_units, removals);
            }
            Ok(GameplayServerMessage::Tick { .. }) => {}
            Ok(GameplayServerMessage::ResourceState(state)) => {
                // Amounts belong to the world, not to a camera: a newer
                // subscription does not make them stale.
                let [begin, complete] = state.snapshot_ends();
                let delta = state.from_revision.is_some();
                let retired: Vec<_> = state
                    .changes
                    .iter()
                    .filter(|c| c.remaining == 0)
                    .flat_map(|c| [c.id as u32, (c.id >> 32) as u32])
                    .collect();
                if client.resources.apply_at(state, super::now()) {
                    super::strategic::strategic_depleted(&retired, begin, complete, delta);
                } else {
                    reconnect(
                        &mut client,
                        "resource state out of sync; reconnect required",
                    );
                }
            }
            Ok(GameplayServerMessage::FogState(state)) => {
                sightings::receive_fog(&mut client, state)
            }
            Ok(GameplayServerMessage::FogDelta(delta)) => {
                if !sightings::receive_fog_delta(&mut client, &delta) {
                    reconnect(&mut client, "fog out of sync; reconnect required");
                }
            }
            Ok(GameplayServerMessage::Projectiles {
                revision,
                tick,
                projectiles,
            }) => {
                if revision == client.revision && tick.0 >= client.village.projectile_tick {
                    let _ = client
                        .canvas
                        .set_attribute("data-projectiles", &projectiles.len().to_string());
                    client.village.projectile_tick = tick.0;
                    let hz = client.config.tick_hz;
                    record_shots(&mut client.village, &projectiles, tick.0, hz);
                    client.village.projectiles = projectiles;
                    client.rendered_frame.invalidate();
                }
            }
            Ok(GameplayServerMessage::Diplomacy(view)) if view.revision == client.revision => {
                village::diplomacy::sync(&mut client, view);
            }
            Ok(GameplayServerMessage::Relics(view)) if view.revision == client.revision => {
                village::relics::sync(&mut client, view);
            }
            // A camera request advances the revision while the prior view drains.
            Ok(GameplayServerMessage::Diplomacy(_) | GameplayServerMessage::Relics(_)) => {}
            Ok(GameplayServerMessage::Camps(camps)) => {
                village::construction::editor::sync(&mut client, camps);
            }
            Ok(GameplayServerMessage::Armies(armies)) => {
                village::production::army::sync(&armies);
            }
            Ok(GameplayServerMessage::HierarchyAlerts {
                revision, alerts, ..
            }) => alerts::hierarchy(&mut client, revision, &alerts),
            Ok(GameplayServerMessage::WildlifeState {
                revision,
                tick,
                animals,
            }) => {
                sightings::sync_animals(&mut client, revision, tick, animals);
            }
            Ok(GameplayServerMessage::WorldReset { .. }) => {
                controls::navigation::navigation_alerts_world("");
                client.order_feedback.clear();
                client.village.pending_training.clear();
                village::production::army::sync(&Default::default());
                clear_world(&mut client);
                client.primary = None;
                if !client.surface_fixture {
                    client.map_content_hash = None;
                    client.focus_map_hash = None;
                }
                client.camera.focus_elevation_meters = 0.0;
                lifecycle::forget_session(&mut client);
                controls::map_changed(None, false);
                client.status = "map changed; reconnecting".to_owned();
            }
            Ok(GameplayServerMessage::CommandAck {
                sequence,
                result,
                applied_tick,
            }) => {
                village::construction::strategic::acknowledge(&mut client, sequence, result);
                village::production::army::acknowledge(sequence, result);
                let own = village::diplomacy::acknowledge(&mut client, sequence, result);
                let observed = client.village.tick;
                client.village.pending_training.acknowledge(
                    sequence,
                    result,
                    applied_tick.0,
                    observed,
                );
                // A refused diplomacy order is not a refused attack.
                let shown = if own {
                    aoe_protocol::CommandResult::Accepted
                } else {
                    result
                };
                client.status = client
                    .order_feedback
                    .acknowledge(sequence, shown)
                    .to_owned();
                if shown != aoe_protocol::CommandResult::Accepted {
                    client.last_error = Some(client.status.clone());
                }
            }
            Ok(GameplayServerMessage::SubscriptionRejected {
                revision,
                code: 413,
            }) => subscription::refuse_over_limit(&mut client, revision),
            Ok(GameplayServerMessage::Error { code: 429, .. }) => {
                retry_refused_view(&mut client, now());
            }
            Ok(GameplayServerMessage::Error { message, .. }) => {
                client.status = format!("server error: {message}");
                client.last_error = Some(client.status.clone());
            }
            _ => {
                reconnect(&mut client, "protocol error; reconnect required");
            }
        }
    });
    socket.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

    let closed = Rc::downgrade(&shared);
    let onclose = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        let Some(closed) = closed.upgrade() else {
            return;
        };
        let client = &mut *closed.borrow_mut();
        if client.connection_id == id {
            lifecycle::record_close(client, &event);
        }
    });
    socket.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    shared.borrow_mut().connection_callbacks = Some(ConnectionCallbacks {
        socket,
        _onopen: onopen,
        _onmessage: onmessage,
        _onclose: onclose,
    });
    Ok(())
}

/// Tells the loading screen whether the first snapshot has focused the town,
/// so a hidden scout marker before that snapshot is not read as "no scout".
fn mark_town_focused(client: &Client) {
    let value = if client.village.focused {
        "true"
    } else {
        "false"
    };
    let _ = client.canvas.set_attribute("data-town-focused", value);
}
