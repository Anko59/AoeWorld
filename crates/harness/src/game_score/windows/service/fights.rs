//! What fought in a window: blows, visits, kills and losses.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Fights {
    /// Completed seats taken intact as a percentage of captures plus
    /// razes in this window. Absent if no seat fell.
    pub capture_percent: Option<u64>,
    pub hits: u64,
    pub attacker_ticks: u64,
    pub attack_searches: u64,
    /// Attacker steps, held-battle contact checks and round members: one
    /// visit whatever its kind (#1742).
    pub combat_visits: u64,
    /// First blows after contact, and the ticks they waited in all.
    pub first_blows: u64,
    pub first_blow_wait_ticks: u64,
    pub kills: u64,
    /// Units and buildings lost.
    pub losses: u64,
    /// Resources credited by death refunds and razing rewards in the window.
    pub combat_rewards: u64,
    /// Retaliation orders issued by Rust AI seats in the window.
    pub counter_attacks: u64,
}

pub(super) fn capture_percent(counters: &std::collections::BTreeMap<String, u64>) -> Option<u64> {
    let count = |name: &str| counters.get(name).copied().unwrap_or_default();
    let (captures, razes) = (count("domains_captured"), count("seats_razed"));
    let falls = u128::from(captures) + u128::from(razes);
    (u128::from(captures) * 100)
        .checked_div(falls)
        .map(|p| p as u64)
}
