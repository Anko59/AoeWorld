//! A council belongs to one match. Only ordinary admitted commands cross into replay.
use super::{GameplayService, PendingAction, QueuedCommand, tick::IntakeOrder};
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};
use aoe_protocol::CommandResult;
use aoe_simulation::{BuildingKind as B, GameWorld, UnitKind as U};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};

mod audience;
mod orders;
mod provider;
mod roles;
mod specialist_reports;
#[cfg(test)]
mod tests;
mod view;
pub(crate) use audience::audience;
static MODEL: OnceLock<Arc<dyn provider::Model>> = OnceLock::new();

pub(crate) fn start(base: String, model: String, key: String) {
    let _ = MODEL.set(Arc::new(provider::Endpoint { base, model, key }));
}

#[derive(Default, Deserialize, Serialize, Clone)]
#[serde(default)]
struct Call {
    amount: u32,
    threshold: u32,
    buy: bool,
    tool: String,
    actor: String,
    place: String,
    item: String,
    text: String,
    seat: String,
    seconds: u32,
    urgency: String,
    filter: String,
    since: u64,
    weights: [u8; 4],
    id: u64,
    priority: u8,
    deadline: Option<u64>,
}

#[derive(Default)]
pub(super) struct Council(Mutex<State>);

#[derive(Default)]
struct State {
    realms: BTreeMap<PlayerId, Realm>,
    next: u64,
}

#[derive(Default)]
struct Realm {
    seats: BTreeMap<String, Seat>,
    board: VecDeque<String>,
    held: std::collections::BTreeSet<EntityId>,
}

#[derive(Default)]
struct Seat {
    occupant: Option<EntityId>,
    share: u8,
    requested_share: Option<u8>,
    next: u64,
    alert: u64,
    signals: Vec<String>,
    province_seen: BTreeMap<u64, u64>,
    sample: u64,
    busy: bool,
    speaking_until: u64,
    absent: bool,
    inbox: VecDeque<String>,
    managers: Vec<String>,
    history: VecDeque<String>,
    notes: String,
    orders: VecDeque<Order>,
    answer: Option<Option<Vec<Call>>>,
    spent: [u32; 4],
    reset: u64,
}

struct Order {
    target: Option<TileCoord>,
    id: u64,
    call: Call,
    status: String,
    approved: bool,
    pending: Option<QueuedCommand>,
    actor: EntityId,
    cost: [u32; 4],
}

fn push(log: &mut VecDeque<String>, line: String) {
    if log.len() >= 24 {
        log.pop_front();
    }
    log.push_back(line[..line.floor_char_boundary(1024)].to_owned());
}

impl Council {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn intake(
        self: &Arc<Self>,
        game: &GameplayService,
        w: &GameWorld,
        pending: &mut Vec<IntakeOrder>,
    ) {
        let Some(model) = MODEL.get() else { return };
        if game.playback().is_some() {
            return;
        }
        let first = pending.len();
        let tick = w.tick().0;
        let hz = u64::from(w.config().tick_hz.max(1));
        let mut state = self.lock();
        let State { realms, next } = &mut *state;
        for slot in game.slots.iter().filter(|s| s.human) {
            let p = slot.player;
            let realm = realms.entry(p).or_default();
            if tick.is_multiple_of(hz) || !realm.seats.is_empty() {
                realm.sync(w, p);
            }

            realm.held.retain(|id| orders::still_held(w, p, *id));
            for order in pending
                .iter()
                .filter(|o| o.player == p && o.session_id != u64::MAX - 1)
            {
                orders::hold(&order.command.action, &mut realm.held);
            }
            if realm.seats.is_empty() {
                continue;
            }
            for role in realm.seats.keys().cloned().collect::<Vec<_>>() {
                let Some(mut seat) = realm.seats.remove(&role) else {
                    continue;
                };
                if let Some(percent) = seat.requested_share.take()
                    && let Some(occupant) = seat.occupant
                {
                    seat.share = percent;
                    pending.push(IntakeOrder {
                        session_id: u64::MAX - 1,
                        player: p,
                        issuer: aoe_simulation::OrderIssuer::Player,
                        command: QueuedCommand::recorded(PendingAction::CouncilShare {
                            occupant,
                            percent,
                        })
                        .into_pending(),
                    });
                }
                if let Some(answer) = seat.answer.take() {
                    seat.busy = false;
                    seat.absent = answer.is_none();
                    if let Some(calls) = answer {
                        for call in calls {
                            if call.tool == "say_to_king" {
                                seat.speaking_until = tick + 5 * hz;
                            }
                            if call.tool == "wait" {
                                seat.next = tick + u64::from(call.seconds.clamp(1, 60)) * hz;
                            }
                            seat.apply(&role, call, realm, next);
                        }
                    } else {
                        push(
                            &mut seat.history,
                            "Adviser absent. The model did not answer.".into(),
                        );
                        seat.next = tick + 60 * hz;
                    }
                }
                seat.dispatch(game, w, p, &role, &realm.held, pending);
                let event = !seat.busy && seat.event(w, p, &role);
                if !seat.busy && (tick >= seat.next || !seat.inbox.is_empty() || event) {
                    seat.busy = true;
                    seat.next = tick + 60 * hz;
                    let context = seat.context(w, p, &role, realm);
                    let owner = Arc::downgrade(self);
                    let occupant = seat.occupant;
                    let name = role.clone();
                    let model = model.clone();
                    tokio::task::spawn_blocking(move || {
                        let answer = provider::wake(model.as_ref(), &name, context);
                        if let Some(owner) = owner.upgrade()
                            && let Some(s) = owner
                                .lock()
                                .realms
                                .get_mut(&p)
                                .and_then(|r| r.seats.get_mut(&name))
                            && s.occupant == occupant
                        {
                            s.answer = Some(answer);
                        }
                    });
                }
                realm.seats.insert(role, seat);
            }
        }
        // Keep the recorded order identical to execution, including the
        // recruits that wait for farms, houses and repairs this tick.
        pending[first..].sort_by_key(|entry| entry.command.action.after_town());
    }

    pub(super) fn verdict(&self, id: u64, result: CommandResult) {
        if id == 0 {
            return;
        }
        for seat in self
            .lock()
            .realms
            .values_mut()
            .flat_map(|r| r.seats.values_mut())
        {
            if let Some(order) = seat.orders.iter_mut().find(|o| o.id == id) {
                order.status = if result == CommandResult::Accepted {
                    "accepted".into()
                } else {
                    for (spent, cost) in seat.spent.iter_mut().zip(order.cost) {
                        *spent = spent.saturating_sub(cost);
                    }
                    format!("refused: {result:?}")
                };
                break;
            }
        }
    }
}

impl Realm {
    fn sync(&mut self, w: &GameWorld, p: PlayerId) {
        let mut current = BTreeMap::new();
        for palace in w.player_buildings_of(p, B::Wonder) {
            for g in &palace.garrison {
                let share = match g.unit.kind {
                    U::Marshal => 30,
                    U::Chancellor => 40,
                    U::HighChaplain | U::HighAdmiral | U::Spymaster | U::MasterOfCoin => 10,
                    _ => continue,
                };
                let name = format!("{:?}", g.unit.kind);
                let occupant = Some(g.unit.id);
                let seat = self
                    .seats
                    .remove(&name)
                    .filter(|s| s.occupant == occupant)
                    .unwrap_or_else(|| Seat {
                        occupant,
                        share,
                        ..Seat::default()
                    });
                current.insert(name, seat);
            }
        }
        self.seats = current;
    }
}

impl Seat {
    fn apply(&mut self, role: &str, call: Call, realm: &mut Realm, next: &mut u64) {
        let text: String = call.text[..call.text.floor_char_boundary(1024)].to_owned();
        match call.tool.as_str() {
            "fleets" | "threat_map" | "trade" | "notes_read" | "armies" | "province_ledger"
            | "realm_overview" | "provinces" | "reports" | "my_orders" | "wait" => (),
            "notes" | "notes_write" => {
                if !text.is_empty() {
                    self.notes = text;
                }
            }
            "say_to_king" => push(
                &mut self.history,
                format!("{role} {} — {text}", call.urgency),
            ),
            "message_seat" => {
                if let Some(other) = realm.seats.get_mut(&call.seat) {
                    push(&mut other.inbox, format!("Report from {role}: {text}"));
                }
            }
            "council_board" => {
                if !text.is_empty() {
                    push(&mut realm.board, format!("{role}: {text}"));
                }
            }
            "relics" if role == "HighChaplain" && call.actor.is_empty() => (),
            "cancel_order" => self.cancel(call.id),
            _ => {
                // Replace a pending intent only for its intended receiver. Completed
                // admissions are history: the next wake may recruit another soldier.
                self.orders.retain(|o| {
                    o.call.tool != call.tool
                        || o.call.place != call.place
                        || o.call.actor != call.actor
                        || o.call.item != call.item
                        || !matches!(o.status.as_str(), "queued" | "asks" | "held by the King")
                });
                if self.orders.len() >= 32 {
                    self.orders.pop_front();
                }
                *next += 1;
                self.orders.push_back(Order {
                    target: None,
                    id: *next,
                    call,
                    status: "queued".into(),
                    approved: false,
                    pending: None,
                    actor: EntityId(0),
                    cost: [0; 4],
                });
            }
        }
    }
    fn cancel(&mut self, id: u64) {
        if let Some(order) = self.orders.iter_mut().find(|o| {
            o.id == id && matches!(o.status.as_str(), "queued" | "asks" | "held by the King")
        }) {
            order.pending = None;
            order.status = "cancelled".into();
        }
    }
    fn ledger(&self) -> Vec<Value> {
        self.orders.iter().map(|o|json!({"id":o.id,"goal":o.call.tool,"actor":o.call.actor,"place":o.call.place,"item":o.call.item,"amount":o.call.amount,"buy":o.call.buy,"threshold":o.call.threshold,"status":o.status,"cost":o.cost,"priority":o.call.priority,"deadline":o.call.deadline})).collect()
    }
}
