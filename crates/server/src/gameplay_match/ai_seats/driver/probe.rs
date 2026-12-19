//! A local recording of the deliveries to one stepped seat. No simulation
//! objects, candidate memory, timings or candidate orders enter the stream.
use super::*;
use aoe_simulation::civilisation::CivilisationRules;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Frame {
    messages: Vec<GameplayServerMessage>,
    loaded: Vec<Loaded>,
    observation: Option<Observation>,
    decided: bool,
}

#[derive(Serialize, Deserialize)]
pub(in crate::gameplay_match) struct Probe {
    welcome: GameplayServerMessage,
    rules: Option<CivilisationRules>,
    frames: Vec<Frame>,
}

impl Probe {
    pub(super) fn new(welcome: GameplayServerMessage, rules: Option<CivilisationRules>) -> Self {
        Self {
            welcome,
            rules,
            frames: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, loaded: &[Loaded], observation: &Option<Observation>) {
        self.frames.push(Frame {
            messages: Vec::new(),
            loaded: loaded.to_vec(),
            observation: observation.clone(),
            decided: false,
        });
    }

    pub(super) fn message(&mut self, message: &GameplayServerMessage) {
        if let Some(frame) = self.frames.last_mut() {
            frame.messages.push(message.clone());
        }
    }

    pub(super) fn decision(&mut self) {
        if let Some(frame) = self.frames.last_mut() {
            frame.decided = true;
        }
    }

    pub(in crate::gameplay_match) fn peak_units(&self) -> usize {
        self.frames
            .iter()
            .filter_map(|frame| frame.observation.as_ref())
            .map(|observation| observation.units.len())
            .max()
            .unwrap_or_default()
    }

    pub(in crate::gameplay_match) fn decisions(&self) -> usize {
        self.frames.iter().filter(|f| f.decided).count()
    }

    pub(in crate::gameplay_match) fn replay(
        self,
        config: AiConfig,
        mut toggle: impl FnMut(),
    ) -> Result<usize, String> {
        let mut mirror = Mirror::new(&self.welcome).ok_or("invalid probe welcome")?;
        if let Some(rules) = self.rules {
            mirror.set_civilisation(Civilisation::from_rules(rules));
        }
        let (sender, receiver) = mpsc::channel(SEAT_QUEUE);
        let mut seat = Seat::new(1, receiver, mirror, 1, config);
        let mut decisions = 0;
        for frame in self.frames {
            for message in frame.messages {
                sender
                    .try_send(message)
                    .map_err(|_| "probe queue overflow")?;
            }
            if frame.decided {
                toggle();
            }
            seat.feed(frame.loaded, frame.observation);
            if frame.decided {
                toggle();
            }
            if seat.due() != frame.decided {
                return Err("probe decision schedule mismatch".into());
            }
            if frame.decided {
                toggle();
                let orders = seat.decide();
                toggle();
                std::hint::black_box(orders);
                decisions += 1;
            }
            seat.wanted_chunks();
        }
        Ok(decisions)
    }
}
