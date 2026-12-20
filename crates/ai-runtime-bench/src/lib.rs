//! Native Rust against WASM for AI candidates (#2384, plan #2316 task 29).
//! The decision code is `aoe-ai-decide`; this crate feeds both backends the
//! same observations and measures what each costs.
pub mod compile;
pub mod fixtures;
pub mod guest;
pub mod report;
pub mod wasm;

/// The native backend: the decision called directly in this process.
pub struct NativeBot;

impl NativeBot {
    pub fn decide(&mut self, observation: &[u8]) -> Result<Vec<u8>, String> {
        Ok(aoe_ai_decide::decide(observation))
    }
}
