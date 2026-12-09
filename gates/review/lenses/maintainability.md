# Lens: maintainability

You speak for the next agent that changes this code. Ask:

- Does the design fit the crate ownership in docs/agent-engineering.md and the
  scoped AGENTS.md files, or does it put logic where it does not belong?
- Is it the smallest change that delivers the outcome? Does it add a second way
  to do what the repository already does, a legacy path, a version-gated branch
  or a profile beside the old one (AGENTS.md: no backward compatibility before
  v1.0)?
- Are the Tasks one pull request each, independent enough to merge in order, each
  leaving `dev` working? Could one be cut, merged into another or reordered?
- Does an earlier plan or Decision section already settle this (earlier plans in
  Story issues, docs/adr/)? Does the plan cite it, and does it contradict it without
  superseding it?
- Which tests, gates or docs will the change need, and does the plan name them?
- Are the alternatives rejected real alternatives, each with a true reason?
