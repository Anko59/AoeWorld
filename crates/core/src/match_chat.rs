use crate::PlayerId;
use serde::{Deserialize, Deserializer, Serialize};
use std::{borrow::Cow, collections::VecDeque, sync::Arc};

pub const MAX_MATCH_CHAT: usize = 32;
pub const MAX_MATCH_CHAT_TEXT_BYTES: usize = 280;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum MatchChatAudience {
    Allies,
    Private(PlayerId),
    Everyone,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum MatchChatBody {
    Text(#[serde(deserialize_with = "bounded_text")] String),
    Taunt(u8),
}

impl MatchChatBody {
    pub fn parse(line: &str, require_slash: bool) -> Option<Self> {
        let line = line.trim();
        if !valid_text(line) {
            return None;
        }
        let command = line
            .strip_prefix('/')
            .or_else(|| (!require_slash).then_some(line));
        command
            .filter(|command| command.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|command| command.parse::<u8>().ok())
            .filter(|&code| valid_taunt(code))
            .map(Self::Taunt)
            .or_else(|| Some(Self::Text(line.to_owned())))
    }

    pub fn valid(&self) -> bool {
        match self {
            Self::Text(line) => valid_text(line),
            Self::Taunt(code) => valid_taunt(*code),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MatchChatEntry {
    pub id: u64,
    pub from: PlayerId,
    pub audience: MatchChatAudience,
    pub body: MatchChatBody,
}

impl MatchChatEntry {
    pub fn valid_for(&self, viewer: PlayerId) -> bool {
        self.id > 0
            && self.body.valid()
            && match self.audience {
                MatchChatAudience::Private(to) => {
                    self.from != to && (viewer == self.from || viewer == to)
                }
                _ => true,
            }
    }
}

/// A seat's recent transcript, limited to what fits in a diplomacy frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MatchChatLog(VecDeque<Arc<MatchChatEntry>>);

impl MatchChatLog {
    pub fn push(&mut self, entry: Arc<MatchChatEntry>) {
        self.0.truncate(MAX_MATCH_CHAT - 1);
        self.0.push_front(entry);
    }

    pub fn entries(&self) -> impl Iterator<Item = &MatchChatEntry> {
        self.0.iter().rev().map(Arc::as_ref)
    }

    pub fn is_bounded(&self) -> bool {
        self.0.len() <= MAX_MATCH_CHAT
    }
}

fn valid_taunt(code: u8) -> bool {
    (1..=105).contains(&code)
}

fn valid_text(line: &str) -> bool {
    !line.is_empty()
        && line.len() <= MAX_MATCH_CHAT_TEXT_BYTES
        && line.trim() == line
        && !line.chars().any(char::is_control)
}

fn bounded_text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let text = Cow::<str>::deserialize(d)?;
    if !valid_text(&text) {
        return Err(serde::de::Error::custom("invalid match chat text"));
    }
    Ok(text.into_owned())
}

#[cfg(test)]
mod tests;
