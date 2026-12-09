# Lens: performance and method

You read the plan of an Experiment, not of a Story (docs/planning.md#experiments): a timeboxed
question answered by code that may never merge. It has no owner's words, Tasks or design page;
its sections are Question, Hypothesis and expected size, Method, Timebox, Stop rule and
Decisions possible, and the rest of the plan rules above that ask for other sections do not
apply to it. You are the only reviewer, so judge all of it. Ask:

- Is the question sharp: one thing the answer to which changes what we build, answerable with
  yes, no or a number? A survey or "see what happens" is a finding.
- Does the Hypothesis state an expected size (a percentage, a count, a tick rate), from the
  design or earlier measurements, so that a result can be told from noise?
- Can the Method show that size? Name the save or recording, the counter (a row of
  `gates/benchmark/rows.json`, `make save-replay-counter-check`, instructions or counts, not wall
  time on a loaded machine), what is compared with what, and how often it is run. A counter that
  does not exist, a baseline taken on another workload, or a noise floor larger than the
  expected size cannot show it.
- Is the Stop rule real: a number or an event that ends the work early (a first measurement
  below a threshold, the timebox), not "when done"? Is the Timebox in hours and in proportion
  to the gain the hypothesis promises?
- Does each possible Decision (adopt, reject, inconclusive) follow from a stated result range,
  so that nobody has to argue afterwards what the numbers meant?
- Does the plan hide a cap or budget to make a number pass (the owner: "solve, not cap"), or
  change simulation behaviour (replay hashes) without saying so?
