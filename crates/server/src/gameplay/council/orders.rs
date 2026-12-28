use super::super::{economy::wire_kind, preparation::Request};
use super::*;
use PendingAction as A;
use aoe_protocol::GovernorCommand;

pub(super) fn hold(action: &A, held: &mut std::collections::BTreeSet<EntityId>) {
    let ids = match action {
        A::Each(actions) => {
            for a in actions {
                hold(a, held);
            }
            return;
        }
        A::Governor {
            governor_id,
            command: GovernorCommand::Release,
        } => {
            held.remove(governor_id);
            return;
        }
        A::Governor { governor_id, .. } => std::slice::from_ref(governor_id),
        A::MoveSelection(m) => &m.unit_ids[..],
        A::Formation { unit_ids, .. }
        | A::StopSelection(unit_ids)
        | A::AttackSelection {
            entity_ids: unit_ids,
            ..
        }
        | A::PatrolSelection(unit_ids, _) => unit_ids,
        A::Move { entity_id, .. }
        | A::Attack { entity_id, .. }
        | A::Stop { entity_id }
        | A::GeneralMoveAlone { entity_id, .. }
        | A::GeneralTraining { entity_id, .. }
        | A::GeneralMix { entity_id, .. }
        | A::Patrol(entity_id, _) => std::slice::from_ref(entity_id),
        _ => return,
    };
    for &id in ids {
        held.insert(id);
    }
}

struct Plan {
    actor: EntityId,
    action: A,
    cost: [u32; 4],
}
fn price(s: aoe_simulation::Stockpile) -> [u32; 4] {
    [s.food, s.wood, s.gold, s.stone]
}

fn plan(
    w: &GameWorld,
    p: PlayerId,
    role: &str,
    c: &Call,
    places: &[view::Place],
) -> Result<Plan, &'static str> {
    let named = |name: &str| places.iter().find(|r| r.name == name);
    let at = || {
        named(&c.place)
            .map(|r| r.at)
            .or_else(|| {
                w.hierarchy_alerts(p)?
                    .iter()
                    .find(|a| format!("Report {}", a.id) == c.place)
                    .map(|a| a.place.tile)
            })
            .ok_or("unknown destination")
    };
    let actor = || {
        named(&c.actor)
            .map(|r| r.id)
            .ok_or("unknown officer or building")
    };
    let mut cost = [0; 4];
    let (id, action) = match (role, c.tool.as_str()) {
        ("Marshal", "march" | "attack" | "defend" | "retreat" | "siege" | "hold")
        | ("Chancellor", "send_pioneer") => {
            let id = actor()?;
            let kind = if role == "Marshal" {
                U::General
            } else {
                U::Pioneer
            };
            if !w.unit(id).is_some_and(|u| u.player == p && u.kind == kind) {
                return Err("wrong officer");
            }
            if c.tool == "hold" {
                (id, A::Stop { entity_id: id })
            } else {
                let destination =
                    WorldPosition::from_tile_center(at()?).map_err(|_| "invalid destination")?;
                (
                    id,
                    A::Move {
                        entity_id: id,
                        destination,
                        queued: false,
                        attack_move: matches!(c.tool.as_str(), "attack" | "defend" | "siege"),
                    },
                )
            }
        }
        ("Marshal", "recruit" | "raise_general") => {
            let id = actor()?;
            let kind = if c.tool == "raise_general" {
                U::General
            } else {
                match c.item.as_str() {
                    "Militia" => U::Militia,
                    "Archer" => U::Archer,
                    _ => return Err("choose Militia or Archer"),
                }
            };
            let s = w
                .player_unit_training(p, kind)
                .ok_or("training unavailable")?
                .cost;
            cost = [s.food, s.wood, s.gold, s.stone];
            (
                id,
                A::Train {
                    building_id: id,
                    kind: wire_kind(kind),
                },
            )
        }
        ("Chancellor", "governor_focus" | "found_town") => {
            let id = actor()?;
            w.governor_card(id).ok_or("Governor not seated")?;
            let command = if c.tool == "found_town" {
                cost = price(B::TownCenter.rules().cost);
                GovernorCommand::FoundTown { near: at()? }
            } else {
                GovernorCommand::Focus { weights: c.weights }
            };
            (
                id,
                A::Governor {
                    governor_id: id,
                    command,
                },
            )
        }
        ("Chancellor", "build" | "fortify" | "road") => {
            let kind = match (c.tool.as_str(), c.item.as_str()) {
                ("fortify", _) => B::PalisadeWall,
                ("road", _) => B::Road,
                ("build", "House") => B::House,
                ("build", "Farm") => B::Farm,
                _ => return Err("choose House or Farm"),
            };
            let origin = at()?;
            let id = w
                .player_units(p)
                .filter(|u| {
                    u.kind == U::Villager && u.task == aoe_simulation::UnitTask::Idle && u.hp > 0
                })
                .min_by_key(|u| {
                    let a = u.position.tile_floor();
                    a.x.abs_diff(origin.x)
                        .saturating_add(a.y.abs_diff(origin.y))
                })
                .ok_or("no idle builder")?
                .id;
            cost = price(kind.rules().cost);
            (
                id,
                A::Build {
                    builder_ids: vec![id],
                    kind: aoe_protocol::BuildingKind::CODES[kind as usize],
                    origin,
                    queued: false,
                },
            )
        }
        ("Chancellor", "research") if c.item == "Wheelbarrow" => {
            let id = actor()?;
            cost = price(aoe_simulation::Tech::Wheelbarrow.rules().cost);
            (
                id,
                A::Research {
                    building_id: id,
                    tech: aoe_protocol::Tech::Wheelbarrow,
                },
            )
        }
        _ => return Err("tool or item outside this seat's authority"),
    };
    Ok(Plan {
        actor: id,
        action,
        cost,
    })
}

fn within(share: u8, spent: [u32; 4], cost: [u32; 4], stock: [u32; 4]) -> bool {
    (0..4).all(|i| {
        cost[i] == 0
            || (u64::from(spent[i]) + u64::from(cost[i])) * 100
                <= u64::from(stock[i]) * u64::from(share)
    })
}

impl Seat {
    pub(super) fn dispatch(
        &mut self,
        game: &GameplayService,
        w: &GameWorld,
        p: PlayerId,
        role: &str,
        held: &std::collections::BTreeSet<EntityId>,
        pending: &mut Vec<IntakeOrder>,
    ) {
        let now = w.tick().0;
        if now >= self.reset {
            self.reset = now + 60 * u64::from(w.config().tick_hz);
            self.spent = [0; 4];
        }
        let mut work: Vec<_> = self
            .orders
            .iter_mut()
            .filter(|o| o.status == "queued")
            .collect();
        if work.is_empty() {
            return;
        }
        work.sort_by_key(|o| std::cmp::Reverse(o.call.priority));
        let places = view::roster(w, p);
        for o in work {
            if o.call.deadline.is_some_and(|t| t < now) {
                o.status = "refused: deadline passed".into();
                continue;
            }
            if o.pending.is_none() {
                let plan = match plan(w, p, role, &o.call, &places) {
                    Ok(plan) => plan,
                    Err(why) => {
                        o.status = format!("refused: {why}");
                        continue;
                    }
                };
                o.actor = plan.actor;
                o.cost = plan.cost;
                let prepared = if let Some(r) = Request::new(w, &plan.action) {
                    if r.owner != p {
                        o.status = "refused: wrong owner".into();
                        continue;
                    }
                    let Ok(flags) = game.preparation.prepare(r.generator, &r.tiles) else {
                        o.status = "refused: terrain busy".into();
                        continue;
                    };
                    flags
                } else {
                    Vec::new()
                };
                o.pending = Some(QueuedCommand {
                    sequence: o.id,
                    action: plan.action,
                    prepared,
                });
            }
            if held.contains(&o.actor) {
                o.status = "held by the King".into();
                o.pending = None;
                continue;
            }
            if !o.approved && !within(self.share, self.spent, o.cost, view::stock(w, p)) {
                o.status = "asks".into();
                continue;
            }
            if !o.pending.as_ref().is_some_and(QueuedCommand::ready) {
                continue;
            }
            let Some(command) = o.pending.take() else {
                continue;
            };
            for (s, c) in self.spent.iter_mut().zip(o.cost) {
                *s = s.saturating_add(c);
            }
            o.status = "applying".into();
            pending.push(IntakeOrder {
                session_id: u64::MAX - 1,
                player: p,
                issuer: aoe_simulation::OrderIssuer::Player,
                command: command.into_pending(),
            });
        }
    }
}
