//! A person's camera moved: the client keeps what it holds and is told what
//! came into view and what left it. A snapshot of a late game carries tens of
//! thousands of buildings, over several ticks, for every step of a pan.
use super::super::{GameplayService, Session, Subscription, fog, frame, relics, wildlife};
use aoe_core::Tick;
use aoe_protocol::{GameplayServerMessage, GameplayUnitState};
use aoe_simulation::GameWorld;

impl GameplayService {
    /// The messages that bring a client holding all of the last tick to the
    /// new region. `None` when it needs a whole snapshot: before its first
    /// tick, when the fog was switched, when the buildings it must hold
    /// depend on the camera (a close view with the fog off), or while the
    /// match is paused.
    pub(in crate::gameplay) fn move_view(
        &self,
        world: &GameWorld,
        session: &mut Session,
        subscription: Subscription,
    ) -> Option<Vec<GameplayServerMessage>> {
        let previous = session.subscription?;
        let open = world.fog_disabled();
        // A far view with the fog off holds every building of the world,
        // wherever it looks. A list only partly sent goes on being sent.
        if session.ai
            || session.behind()
            || session.resident_fog.as_ref()?.disabled != open
            || (open && (previous.unit_zoom || subscription.unit_zoom))
            || self.paused()
        {
            return None;
        }
        let units = self.last_seen(world, session, subscription)?;
        let (entered, left) = difference(&session.resident.units, &units);
        session.resident.units = units;
        let Subscription {
            revision, region, ..
        } = subscription;
        let (player, tick) = (session.viewer, world.tick());
        let had_relics = session.resident_relics.is_some();
        session.resident_relics =
            relics::view(world, player, revision, region, relics::markers(world));
        let relics = session.resident_relics.clone().or_else(|| {
            had_relics.then(|| aoe_protocol::RelicView {
                revision,
                ..aoe_protocol::RelicView::default()
            })
        });
        session.resident_animals = wildlife::animals(world, region, player);
        session.resident_projectiles = wildlife::projectiles(world, region, player);
        let fog = fog::state(world, player, revision, region);
        session.resident_fog = Some(fog.clone());
        session.vision_revision = Some(world.player_vision_revision(player));
        session.subscription = Some(subscription);
        session.subscription_tick = Some(tick);
        if let Some(view) = &mut session.resident_diplomacy {
            view.revision = revision;
        }
        let mut messages = vec![
            GameplayServerMessage::ViewMoved {
                revision,
                tick,
                entered,
                left,
            },
            GameplayServerMessage::FogState(fog),
            GameplayServerMessage::WildlifeState {
                revision,
                tick,
                animals: session.resident_animals.clone(),
            },
            GameplayServerMessage::Projectiles {
                revision,
                tick,
                projectiles: session.resident_projectiles.clone(),
            },
        ];
        messages.extend(relics.map(GameplayServerMessage::Relics));
        Some(messages)
    }

    /// The units in the region as the last tick's broadcast converted them,
    /// when that is also the tick the session holds.
    fn last_seen(
        &self,
        world: &GameWorld,
        session: &Session,
        subscription: Subscription,
    ) -> Option<Vec<GameplayUnitState>> {
        self.fanout_probe
            .with_last_frame(|last| {
                if last.tick() != world.tick() || session.resident.frame != Some(last.generation())
                {
                    return None;
                }
                let lens = frame::Lens {
                    viewer: session.viewer,
                    primary: session.primary_unit_id,
                    region: subscription.region,
                    watch_towns: false,
                };
                let slots = last.current(world, &lens, &mut frame::Scratch::default());
                let seen = super::sendable(slots)?.into_iter();
                let unit = |slot| last.state(slot).for_viewer(session.viewer);
                Some(seen.map(unit).collect())
            })
            .flatten()
    }
}

impl Session {
    /// Whether the client can take the coming tick. One that is behind gets
    /// nothing built for it: what it missed is one rebuild once it has room.
    /// Then the camera it asked for meanwhile becomes its view, and the
    /// tick itself says what comes into it and what leaves it.
    pub(in crate::gameplay) fn catch_up(&mut self, tick: Tick) -> bool {
        if self.behind() || self.sender.capacity() == 0 {
            return false;
        }
        let Some(asked) = self.asked else {
            return true;
        };
        let moved = GameplayServerMessage::ViewMoved {
            revision: asked.revision,
            tick,
            entered: Vec::new(),
            left: Vec::new(),
        };
        if self.sender.try_send(moved).is_ok() {
            self.asked = None;
            self.subscription = Some(asked);
            // Fog and, with the fog off, buildings depend on the camera.
            self.vision_revision = None;
            self.rebuild_buildings = true;
            if let Some(view) = &mut self.resident_diplomacy {
                view.revision = asked.revision;
            }
        }
        true
    }
}

/// Who is in `now` and not in `held`, and the reverse; both are in id order.
fn difference(
    held: &[GameplayUnitState],
    now: &[GameplayUnitState],
) -> (Vec<GameplayUnitState>, Vec<aoe_core::EntityId>) {
    let (mut entered, mut left) = (Vec::new(), Vec::new());
    let mut held = held.iter().peekable();
    for unit in now {
        while let Some(gone) = held.next_if(|before| before.id < unit.id) {
            left.push(gone.id);
        }
        if held.next_if(|before| before.id == unit.id).is_none() {
            entered.push(*unit);
        }
    }
    left.extend(held.map(|gone| gone.id));
    (entered, left)
}
