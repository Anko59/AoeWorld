use super::*;
use aoe_core::{MatchChatAudience, MatchChatBody, MatchChatEntry, MatchChatLog};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Chat {
    sent: u64,
    logs: BTreeMap<PlayerId, MatchChatLog>,
}

impl Chat {
    pub(crate) fn valid(&self, players: &BTreeSet<PlayerId>) -> bool {
        self.logs.iter().all(|(&viewer, log)| {
            players.contains(&viewer)
                && log.is_bounded()
                && log
                    .entries()
                    .try_fold(0, |previous, entry| {
                        let known_recipient = match entry.audience {
                            MatchChatAudience::Private(to) => players.contains(&to),
                            _ => true,
                        };
                        (previous < entry.id
                            && entry.id <= self.sent
                            && players.contains(&entry.from)
                            && known_recipient
                            && entry.valid_for(viewer))
                        .then_some(entry.id)
                    })
                    .is_some()
        })
    }
}

impl GameWorld {
    pub fn send_match_chat(
        &mut self,
        from: PlayerId,
        audience: MatchChatAudience,
        body: MatchChatBody,
    ) -> Result<(), EconomyError> {
        if !self.economy.players.contains_key(&from) {
            return Err(EconomyError::InvalidDiplomaticSeat);
        }
        if !body.valid() {
            return Err(EconomyError::InvalidTarget);
        }
        let recipients = match audience {
            MatchChatAudience::Private(to) => {
                if from == to || !self.economy.players.contains_key(&to) {
                    return Err(EconomyError::InvalidDiplomaticSeat);
                }
                vec![to]
            }
            MatchChatAudience::Allies => self
                .diplomatic_overrides(from)
                .filter(|&(seat, stance)| {
                    stance == DiplomaticStance::Ally && self.surrendered_to(seat).is_none()
                })
                .map(|(seat, _)| seat)
                .collect(),
            MatchChatAudience::Everyone => self
                .economy
                .players
                .keys()
                .copied()
                .filter(|&seat| seat != from)
                .collect(),
        };
        let chat = &mut self.diplomacy.chat;
        let id = chat.sent.checked_add(1).ok_or(EconomyError::Capacity)?;
        chat.sent = id;
        let entry = Arc::new(MatchChatEntry {
            id,
            from,
            audience,
            body,
        });
        for seat in std::iter::once(from).chain(recipients.iter().copied()) {
            chat.logs.entry(seat).or_default().push(Arc::clone(&entry));
        }
        if let MatchChatBody::Taunt(code) = entry.body
            && let Some(message) = request(code)
        {
            for to in recipients {
                let _ = self.send_diplomacy(from, to, message);
            }
        }
        Ok(())
    }

    pub fn match_chat_log(&self, player: PlayerId) -> impl Iterator<Item = &MatchChatEntry> + '_ {
        self.diplomacy
            .chat
            .logs
            .get(&player)
            .into_iter()
            .flat_map(MatchChatLog::entries)
    }

    pub fn match_chat_messages_sent(&self) -> u64 {
        self.diplomacy.chat.sent
    }
}

fn request(code: u8) -> Option<DiplomacyMessage> {
    use DiplomacyMessage::{AttackPlayer, HoldOffensive, RequestStance, RequestTribute};
    use DiplomaticStance::{Ally, Enemy, Neutral};
    Some(match code {
        3..=6 => RequestTribute {
            resource: [
                ResourceKind::Food,
                ResourceKind::Wood,
                ResourceKind::Gold,
                ResourceKind::Stone,
            ][usize::from(code - 3)],
            amount: 100,
        },
        36 => HoldOffensive,
        39 => RequestStance(Ally),
        40 => RequestStance(Enemy),
        41 => RequestStance(Neutral),
        61..=68 => AttackPlayer(PlayerId(u16::from(code - 61))),
        _ => return None,
    })
}
