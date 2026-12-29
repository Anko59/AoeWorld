//! A person's camera moved: the client keeps what it holds and is told what
//! came into view and what left it. A snapshot of a late game carries tens of
//! thousands of buildings, over several ticks, for every step of a pan.
use super::super::{GameplayService, Session, Subscription, economy, fog, frame, relics, wildlife};
use super::subscription::{Delivery, View};
use aoe_protocol::{GameplayServerMessage, GameplayUnitState};
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

impl GameplayService {
    /// The messages that bring a client holding all of the last tick to the
    /// new region. `None` when it needs a whole snapshot: before its first
    /// tick, where it cannot follow, or while the match is paused.
    pub(in crate::gameplay) fn move_view(
        &self,
        world: &GameWorld,
        session: &mut Session,
        subscription: Subscription,
    ) -> Option<View> {
        let sight = session.sight(world);
        if session.ai
            || session.behind()
            || self.paused()
            || !session.can_follow(subscription, sight.all)
        {
            return None;
        }
        let units = self.last_seen(world, session, subscription)?;
        let (entered, left) = difference(&session.resident.units, &units);
        session.resident.units = units;
        let Subscription {
            revision, region, ..
        } = subscription;
        let tick = world.tick();
        let had_relics = session.resident_relics.is_some();
        session.resident_relics =
            relics::view(world, sight, revision, region, relics::markers(world));
        let relics = session.resident_relics.clone().or_else(|| {
            had_relics.then(|| aoe_protocol::RelicView {
                revision,
                ..aoe_protocol::RelicView::default()
            })
        });
        session.resident_animals = wildlife::animals(world, region, sight);
        session.resident_projectiles = wildlife::projectiles(world, region, sight);
        let fog = fog::state(world, sight, revision, region);
        session.resident_fog = Some(fog.clone());
        session.vision_revision = Some(sight.revision(world));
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
        Some(Box::new(messages.into_iter()))
    }

    /// Whether a tick has to answer this camera: the client still takes an
    /// earlier view and another would only put it further behind, or a
    /// broadcast has the frame that says what a move changes, and without it
    /// all would be sent again. No tick comes while the match is paused.
    pub(in crate::gameplay) fn left_to_tick(&self, session: &Session) -> bool {
        if session.ai || self.paused() {
            return false;
        }
        let held = session.asked.or(session.subscription).is_some();
        let moves = session.resident.frame.is_some();
        held && session.behind() || moves && self.fanout_probe.frame_is_out()
    }

    /// Answers the cameras left to the tick while it was broadcast, now that
    /// its frame is back: the next tick can be a whole period away. Where a
    /// move cannot say it all, the next tick answers.
    pub(in crate::gameplay) fn answer_moved(
        &self,
        world: &GameWorld,
        sessions: &mut BTreeMap<u64, Session>,
    ) {
        for (&id, session) in sessions.iter_mut() {
            let Some(asked) = session.asked.filter(|_| !session.asked_whole) else {
                continue;
            };
            if let Some(view) = self.move_view(world, session, asked) {
                session.asked = None;
                self.person_sees(id, session);
                // The next delivery finds a closed queue.
                Delivery::offer(&mut session.subscription_delivery, &session.sender, view);
            }
        }
    }

    /// Whether the client can take the coming tick. One that is behind gets
    /// nothing built for it: what it missed is one rebuild once it has room.
    /// Then the camera it asked for meanwhile becomes its view, and where it
    /// can follow there the tick itself says what comes into it and what
    /// leaves it. A match that stands (not `ticking`: paused, or a recorded
    /// game at its end) has no such tick: the view comes whole, as it does
    /// for an AI seat and for a client that lost its place.
    pub(in crate::gameplay) fn catch_up(
        &self,
        world: &GameWorld,
        id: u64,
        session: &mut Session,
        ticking: bool,
    ) -> bool {
        if session.behind() || session.sender.capacity() == 0 {
            return false;
        }
        let Some(asked) = session.asked.take() else {
            return true;
        };
        let lost = std::mem::take(&mut session.asked_whole);
        let follows = ticking && !lost && !session.ai;
        let view = if follows && session.can_follow(asked, session.sight(world).all) {
            session.follow(world, asked)
        } else {
            self.whole_view(world, session, asked)
        };
        if lost {
            // It may have lost resource amounts too.
            session.resource_revision = None;
        }
        if session.slot.is_none() || view.is_none() {
            self.person_sees(id, session);
        }
        let view = view.unwrap_or_else(|| {
            // Too many units there: the client keeps the view it has.
            let rejection = GameplayServerMessage::SubscriptionRejected {
                revision: asked.revision,
                code: 413,
            };
            Box::new(std::iter::once(rejection))
        });
        // The tick's own delivery finds a closed queue.
        Delivery::offer(&mut session.subscription_delivery, &session.sender, view);
        !session.behind()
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
                    everything: session.sight(world).all,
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
    /// Whether what the client holds still counts in the view `next`. Who sees
    /// everything (`open`) holds, from afar, every building of the world
    /// wherever the camera looks, and a list only partly sent goes on being
    /// sent; up close it holds those in view, and one that only left it must
    /// not look destroyed.
    fn can_follow(&self, next: Subscription, open: bool) -> bool {
        let far = |view: Subscription| !view.unit_zoom;
        self.subscription
            .is_some_and(|held| !open || far(held) && far(next))
            && self
                .resident_fog
                .as_ref()
                .is_some_and(|fog| fog.disabled == open)
    }

    /// Takes up the view `asked`, also after missed ticks: the client keeps
    /// its units until the coming tick corrects them. `None` when more units
    /// are in view than a client may get.
    fn follow(&mut self, world: &GameWorld, asked: Subscription) -> Option<View> {
        let Subscription {
            revision, region, ..
        } = asked;
        if Self::room(economy::view_bound(world, self.viewer, region)).is_none() {
            self.admitted(world, region)?;
        }
        self.subscription = Some(asked);
        // Fog depends on the camera. The buildings of a client that can follow
        // do not, and one that missed a tick was marked for a rebuild then: to
        // rebuild for every step of a pan would compare each known building.
        self.vision_revision = None;
        if let Some(view) = &mut self.resident_diplomacy {
            view.revision = revision;
        }
        // The client forgets the animals it remembers in a new view only
        // when it hears which are there, also when that is none.
        self.resident_animals = wildlife::animals(world, region, self.sight(world));
        let tick = world.tick();
        let messages = [
            GameplayServerMessage::ViewMoved {
                revision,
                tick,
                entered: Vec::new(),
                left: Vec::new(),
            },
            GameplayServerMessage::WildlifeState {
                revision,
                tick,
                animals: self.resident_animals.clone(),
            },
        ];
        Some(Box::new(messages.into_iter()))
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
