//! The seat program around an AI. The league writes this file; an author writes `ai.rs` and `ai/`.
#![forbid(unsafe_code)]
mod ai;

fn main() {
    if let Err(error) = aoe_sdk::program::play(&mut ai::new()) {
        eprintln!("seat program: {error}");
        std::process::exit(1);
    }
}
