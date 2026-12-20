# `make ai-evolve`: one step of the AI agent loop (#2386)

Plan #2316, task 16. One run evaluates one idea:

1. The proposer (`AI_EVOLVE_ARGS="--proposer '<command>'"`, run through `sh -c`) gets
   `AOE_EVOLVE_ID`, `AOE_EVOLVE_PARENT` and `AOE_EVOLVE_DIR`. It writes `<name>.rs` into
   `crates/harness/src/ai_evolve/candidates/` exporting `pub static CANDIDATE` (an
   `aoe_ai::Candidate` that replaces one of `commit_army`, `march`, `bridges`, `landing`,
   `economy`) and prints one JSON line `{"name","module","idea","predicted","falsify"}`:
   `predicted` maps each axis to the expected effect, `falsify` lists the games or tests meant
   to refute the idea. Seats name the candidate by its file name.
2. The loop writes the idea record `.cache/ai-evolve/<id>/idea.json`: id, parent, name, module,
   the idea in one line, the predictions, the falsifying tests, BLAKE3 of the source and the
   proposer.
3. It regenerates `candidates/mod.rs` with this candidate only (earlier proposals in the
   directory are not compiled), so `ai-games --candidates` finds the name, builds the
   harness and records `build_ms` and whether the build was incremental.
4. It plays fixed paired seeds with `ai-games --rotate` (the candidate on one seat, the
   reference AI on the other, then swapped) into `games.jsonl` beside the record.

`candidates/` holds only the generated, empty `mod.rs` on `dev`; candidates live on candidate
branches. Candidates are unreviewed code and run in the headless process without filesystem or
network isolation ([ADR 0007](adr/0007-ai-evolution.md)).
