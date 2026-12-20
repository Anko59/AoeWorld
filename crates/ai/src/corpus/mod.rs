//! The labelled corpus of AI configs and deliberately bad code candidates ("canaries") that
//! the tournament's closeness surrogate is calibrated and attacked with (#2316 tasks 19-21).
//!
//! Corpus-only: nothing in `Brain`, the server or a live match refers to this module. A canary
//! is reached only when the headless runner resolves its `canary-` name from a seat's `code`
//! field, and `corpus.json` is only read by `configs`. Each canary plays one known style badly
//! and counts the decisions that style changed in `Blackboard::stats` (`canary_*`).
//!
//! Play the whole corpus once on the river cut, one entry per game against today's AI:
//! `make ai-games AI_GAMES_ARGS='--corpus all --source-package <world hash>.json --cut river20
//! --seats 20 --games 1 --out .cache/ai-games/corpus.jsonl'` (one entry by name:
//! `--corpus canary-hoarder`). Each line's `candidates[0]` holds the entry's name and hash.
use crate::candidate::{Candidate, Decision, Reference};
use crate::config::Config;
use crate::context::Context;
use crate::play::combat::march::Purpose;
use crate::view::{Tile, Unit};

/// Bank resources: it marks everything spent before the managers run, so nothing is bought.
static HOARDER: Canary = Canary("canary-hoarder", Style::Hoarder);
/// Never attack; the data config adds towers and walls.
static TURTLE: Canary = Canary("canary-turtle", Style::Turtle);
/// One early attack with everything (the data config makes the army small and never retreats).
static ALL_IN: Canary = Canary("canary-all-in", Style::AllIn);
/// Train an army that never moves out.
static IDLE_ARMY: Canary = Canary("canary-idle-army", Style::IdleArmy);
/// Attacks, but never builds bridges or lands from the water.
static BRIDGELESS: Canary = Canary("canary-bridgeless", Style::Bridgeless);

pub static ALL: &[&dyn Candidate] = &[&HOARDER, &TURTLE, &ALL_IN, &IDLE_ARMY, &BRIDGELESS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Hoarder,
    Turtle,
    AllIn,
    IdleArmy,
    Bridgeless,
}

#[derive(Debug)]
struct Canary(&'static str, Style);

/// What a hoarder marks as already spent: more than any stockpile.
const EVERYTHING: u32 = 1 << 30;

impl Candidate for Canary {
    fn name(&self) -> &'static str {
        self.0
    }

    fn commit_army(&self, ctx: &mut Context<'_>, army: &[Unit]) -> Decision {
        match self.1 {
            Style::Turtle | Style::IdleArmy => {
                if army.len() >= ctx.config.attack_army_size as usize {
                    ctx.board.bump("canary_held_attack");
                }
                Ok(())
            }
            Style::AllIn => {
                let before = ctx.board.stats.get("attacks_launched").copied();
                let done = Reference.commit_army(ctx, army);
                if ctx.board.stats.get("attacks_launched").copied() != before {
                    ctx.board.bump("canary_all_in_launch");
                }
                done
            }
            Style::Hoarder | Style::Bridgeless => Reference.commit_army(ctx, army),
        }
    }

    fn march(
        &self,
        ctx: &mut Context<'_>,
        army: &[Unit],
        middle: Tile,
        goal: Tile,
        purpose: Purpose,
    ) -> Decision {
        Reference.march(ctx, army, middle, goal, purpose)
    }

    fn bridges(&self, ctx: &mut Context<'_>) -> Decision {
        if self.1 == Style::Bridgeless {
            ctx.board.bump("canary_skipped_bridge_step");
            return Ok(());
        }
        Reference.bridges(ctx)
    }

    fn landing(&self, ctx: &mut Context<'_>) -> Decision {
        match self.1 {
            Style::Bridgeless => {
                ctx.board.bump("canary_skipped_landing_step");
                Ok(())
            }
            // The first manager of every decision: nothing after it can afford anything.
            Style::Hoarder => {
                ctx.spent = [EVERYTHING; 4];
                ctx.board.bump("canary_banked_decision");
                Ok(())
            }
            _ => Reference.landing(ctx),
        }
    }
}

pub fn canary(name: &str) -> Option<&'static dyn Candidate> {
    ALL.iter()
        .copied()
        .find(|candidate| candidate.name() == name)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    code: Option<String>,
    #[serde(flatten)]
    config: Config,
}

/// Every corpus entry as a seat config with its code candidate resolved; `name` is unique.
pub fn configs() -> Result<Vec<Config>, String> {
    let entries: Vec<Entry> =
        serde_json::from_str(include_str!("corpus.json")).map_err(|error| error.to_string())?;
    let mut configs = Vec::<Config>::new();
    for entry in entries {
        let mut config = entry.config;
        if let Some(code) = &entry.code {
            config.strategy = canary(code).ok_or_else(|| format!("unknown canary {code:?}"))?;
        }
        if configs.iter().any(|seen| seen.name == config.name) {
            return Err(format!("duplicate corpus name {:?}", config.name));
        }
        config.validate_against_default()?;
        configs.push(config);
    }
    Ok(configs)
}
