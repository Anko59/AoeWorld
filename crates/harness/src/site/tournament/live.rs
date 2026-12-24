//! What the tournament is doing right now (`status.json`): who writes, what is
//! being played and tested, and the dollars spent against each limit. These
//! pass to the page as they are read, once their text is cleaned.
use super::read::{clean, valid_id};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

/// Longest list published; the tournament runs far fewer of anything at once.
const MOST: usize = 60;

/// A list where an entry of an unexpected shape is left out, not the whole file.
pub(crate) fn tolerant<'de, D, T>(input: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let serde_json::Value::Array(entries) = serde_json::Value::deserialize(input)? else {
        return Ok(Vec::new());
    };
    Ok(entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect())
}

/// A coding agent at work on an AI.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Mutator {
    id: String,
    pub(crate) name: String,
    model: String,
    effort: String,
    /// `scratch`, `improve` or `combine`.
    job: String,
    pub(crate) brief: String,
    from: Vec<String>,
    doing: String,
    minutes: Option<f64>,
    of_minutes: Option<f64>,
    practice_games: Option<u64>,
    usd: Option<f64>,
}

/// A game under way.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Playing {
    stage: String,
    purpose: String,
    map: String,
    minutes: Option<f64>,
    pub(crate) ais: Vec<String>,
}

/// An AI that waits for its tests, or a job that ended without one.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Waiting {
    id: String,
    name: String,
    brief: String,
    pub(crate) why: String,
}

/// The final being played; its result comes as `final-round-<n>.json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct RunningFinal {
    round: u64,
    result_by: String,
    pub(crate) ais: Vec<String>,
    games: Option<u64>,
    of_games: Option<u64>,
}

/// Nothing for a final of an unexpected shape.
fn final_or_none<'de, D: Deserializer<'de>>(input: D) -> Result<Option<RunningFinal>, D::Error> {
    let value = serde_json::Value::deserialize(input)?;
    Ok(serde_json::from_value(value).ok())
}

/// What one coding agent has cost; without a limit it runs on a subscription.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Spending {
    pub(crate) name: String,
    on: bool,
    pub(crate) usd: Option<f64>,
    pub(crate) cap_usd: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Live {
    #[serde(deserialize_with = "tolerant")]
    pub(crate) mutators: Vec<Mutator>,
    #[serde(deserialize_with = "tolerant")]
    pub(crate) running: Vec<Playing>,
    #[serde(deserialize_with = "tolerant")]
    pub(crate) waiting: Vec<Waiting>,
    #[serde(deserialize_with = "tolerant")]
    pub(crate) postponed: Vec<Waiting>,
    #[serde(deserialize_with = "tolerant")]
    pub(crate) costs: Vec<Spending>,
    #[serde(rename = "final", deserialize_with = "final_or_none")]
    pub(crate) playing_final: Option<RunningFinal>,
    /// What the ranking does not cover yet, in the tournament's own words.
    #[serde(deserialize_with = "tolerant")]
    pub(crate) limits: Vec<String>,
}

impl Live {
    pub(crate) fn clean(&mut self, user: &str) {
        self.mutators.retain(|one| valid_id(&one.id));
        self.waiting.retain(|one| valid_id(&one.id));
        self.mutators.truncate(MOST);
        self.running.truncate(MOST);
        self.waiting.truncate(MOST);
        self.postponed.truncate(MOST);
        self.costs.truncate(MOST);
        self.limits.truncate(MOST);
        let tidy = |texts: &mut [&mut String]| {
            for text in texts {
                **text = clean(text, user);
            }
        };
        for one in &mut self.mutators {
            one.from.retain(|id| valid_id(id));
            tidy(&mut [
                &mut one.name,
                &mut one.model,
                &mut one.effort,
                &mut one.job,
                &mut one.brief,
                &mut one.doing,
            ]);
        }
        if let Some(one) = &mut self.playing_final {
            one.ais.retain(|id| valid_id(id));
            one.ais.truncate(MOST);
            tidy(&mut [&mut one.result_by]);
        }
        for one in &mut self.running {
            one.ais.retain(|id| valid_id(id));
            tidy(&mut [&mut one.stage, &mut one.purpose, &mut one.map]);
        }
        for one in &mut self.waiting {
            tidy(&mut [&mut one.name, &mut one.brief, &mut one.why]);
        }
        for one in &mut self.postponed {
            tidy(&mut [&mut one.id, &mut one.name, &mut one.brief, &mut one.why]);
        }
        for one in &mut self.costs {
            tidy(&mut [&mut one.name]);
        }
        for text in &mut self.limits {
            *text = clean(text, user);
        }
    }
}
