//! Which AI plays each AI seat of a match (docs/ai-league.md). Seats are listed in
//! slot order without the people, as a match request and a saved game list them.
use crate::GameplayService;
use aoe_ai::levels::Entry;
use aoe_core::PlayerId;

impl GameplayService {
    /// Gives each AI seat, in seat order, the AI chosen for it. A seat with none here,
    /// or past the end of the list, plays today's AI. Call before the seats play.
    pub(crate) async fn choose_ai(&self, chosen: &[Option<&'static Entry>]) {
        let mut world = self.world.write().await;
        let mut families = std::collections::BTreeMap::<_, Vec<PlayerId>>::new();
        for (slot, entry) in self.slots.iter().filter(|s| !s.human).zip(chosen) {
            if let Some(family) = entry.and_then(|e| e.family) {
                let kin = families.entry(family).or_default();
                for &other in kin.iter() {
                    world.introduce(slot.player, other);
                }
                kin.push(slot.player);
            }
        }
        let mut seats = self
            .ai_seats
            .chosen
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let ai = self.slots.iter().filter(|slot| !slot.human);
        *seats = ai
            .zip(chosen)
            .filter_map(|(slot, entry)| Some((slot.player, (*entry)?)))
            .collect();
    }

    /// The AI chosen for `player`'s seat, if one was.
    pub(crate) fn chosen_ai(&self, player: PlayerId) -> Option<&'static Entry> {
        self.ai_seats
            .chosen
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&player)
            .copied()
    }

    /// The id of each AI seat's chosen AI, as a saved game keeps them: in seat
    /// order, and empty when no seat was given one.
    pub(crate) fn chosen_ai_ids(&self) -> Vec<Option<String>> {
        let choices = self.ai_choices();
        if choices.iter().all(|(_, entry)| entry.is_none()) {
            return Vec::new();
        }
        choices
            .into_iter()
            .map(|(_, entry)| entry.map(|entry| entry.id.to_owned()))
            .collect()
    }

    /// Every AI seat in seat order, with the AI chosen for it.
    pub(crate) fn ai_choices(&self) -> Vec<(PlayerId, Option<&'static Entry>)> {
        self.slots
            .iter()
            .filter(|slot| !slot.human)
            .map(|slot| (slot.player, self.chosen_ai(slot.player)))
            .collect()
    }
}
