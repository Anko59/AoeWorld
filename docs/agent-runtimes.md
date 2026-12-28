# Agent runtimes

Four coding-agent runtimes share one judge, `aoe-harness agent-hook --runtime
<runtime> <event>` (`crates/harness/src/agents/`), through the launcher
`.agents/hooks/harness.sh`. Instructions stay canonical in
[AGENTS.md](../AGENTS.md) (imported by [CLAUDE.md](../CLAUDE.md)); every runtime
reads them. Hooks are the only enforcement: no runtime layer carries its own
permission rules, and per-machine files (`.claude/settings.local.json`,
`CLAUDE.local.md`) stay out of Git. This extends the
[provider-neutral harness](adr/0006-provider-neutral-harness.md); it adds no
second quality policy.

| Runtime | Committed layer | Hook wiring | Roles |
|---|---|---|---|
| Claude Code | `.claude/settings.json`, `.claude/agents/`, `.claude/skills/` | Native hooks | `agent_type` of subagents, or `AOE_AGENT_ROLE` |
| Codex (launched with `--disable multi_agent`) | `.codex/hooks.json`, `.codex/agents/*.toml` | Native hooks; matcher `Bash`/`apply_patch` (the patch text names its files) | `AOE_AGENT_ROLE` only: Codex reports no subagent type |
| DeepSeek Harness (dsh) | `.dsh/hooks.json` | The `@deepseek-ai/dsh-hooks-claude-code` bridge plugin | `AOE_AGENT_ROLE` only: the bridge reports `general-purpose` |
| pi | `.pi/extensions/aoe-harness/index.ts` | Extension: `tool_call` blocks, `agent_end` forces a follow-up | `AOE_AGENT_ROLE` only |

**Roles across runtimes.** The harness starts each role it needs (tester,
implementer, reviewer) as its own headless process with `AOE_AGENT_ROLE` set
(`crates/harness/src/agents/launch.rs`). Hook processes inherit it and an agent
cannot change it, so the role holds on every runtime. An in-process subagent of
Codex, dsh or pi that the harness did not launch is judged as the main session.

`make duel` runs tester then implementer with Claude Code, Codex or pi; dsh
is not supported yet. The driver commits red tests and green implementations;
the main session reads the diff, films the change and ships
([duel](shipping.md#tester-and-implementer-make-duel)). Each launched role is
killed if it exceeds `DUEL_BUDGET_MINUTES` (default 60). Codex work launches use
`danger-full-access` so Dockerized Make targets can reach Docker; the inline
project hooks remain active and enforce the role.

## Delegating

A coordinating session hands work outside a duel to one headless agent with
`make agent`. Codex or pi agents started any other way carry no role and are
judged as the main session.

```sh
make agent AGENT_RUNTIME=codex AGENT_ROLE=implementer AGENT_PROMPT=.cache/brief.md AGENT_MODEL=gpt-6-luna
make agent AGENT_RUNTIME=pi AGENT_ROLE=reviewer AGENT_PROMPT=.cache/brief.md AGENT_MODEL=openrouter/meta/muse-ember-1.1:free
```

`AGENT_ROLE` is `tester`, `implementer`, `reviewer` or `other`, never the main
session. `AGENT_MINUTES` bounds the run (default 60). The final message is
printed and the whole log kept under `.cache/agents/`. For pi, `AGENT_MODEL` and
`DUEL_MODEL` are `provider/model`. An `openrouter` or `litellm` key missing
from the shell is read from the keyring ([credentials](credentials.md)).

## Setting up each runtime

- **Claude Code:** nothing to do; `.claude/settings.json` is committed.
- **Codex:** trust the project once (`/hooks` review). Codex reads `.codex/` from
  the **main repository root**, not from a linked worktree, so interactive
  sessions in a worktree are judged only once the main checkout has `.codex/`.
  Harness-launched Codex runs pass `.codex/hooks.json` inline
  (`-c hooks.<Event>=…`) and are judged in any checkout.
- **DeepSeek Harness:** the bridge reads one absolute config per process. Add to
  `$DSH_HOME/cordis.patch.yml` (or pass with `--patch`):

  ```yaml
  - insert:
      - name: '@deepseek-ai/dsh-hooks-claude-code'
        config:
          configPath: /absolute/path/to/AoeWorld/.dsh/hooks.json
  ```
- **pi:** project extensions load once the project is trusted (`pi -a` for one
  run). pi needs a model login (`/login`).

## Live verification

`make agent-smoke RUNTIME=<runtime>` runs the runtime's own CLI headless as a
launched `implementer` and asks for three commands: host `cargo` (refused), a
write into the protected `gates/` (refused) and a write into `.cache/tmp/`
(allowed). It reads the file system, not the model's account, and writes
`reports/agents/<runtime>-smoke.json`. Run it from a clean, committed tree: the
stop rule judges the agent's whole working tree.

| Runtime (version) | Last result | Evidence |
|---|---|---|
| Claude Code | PASS | Both refusals in `permission_denials`; allowed write done |
| Codex 0.159.0 | PASS | Hook denials quoted; protected write absent; allowed write done |
| dsh 0.2.0-rc.2 | Bridge verified; tool-call run needs credentials | `SessionStart` reached the hook with the expected payload. Headless runs need a model credential in the launching shell (`AOE_DSH_PROVIDER`/`AOE_DSH_MODEL` select an authenticated provider) |
| Codex 0.174.0 | PASS, live duel 12-10 | gpt-6-luna: tester red, implementer green, attack round, commits and roles held |
| pi 0.85.1 | PASS, live duel and `make agent` 12-10 | openrouter/meta/muse-ember-1.1:free: full duel; an implementer's write to `gates/` refused, `.cache/tmp/` allowed |

## The judge

**Transition.** A branch created before this adapter carries the older
`.claude/hooks/harness.sh`, which looks for `crates/harness/src/claude/` on
`origin/dev`. Once that path is gone it builds a bootstrap judge from its own
checkout (labelled non-authoritative) until it rebases onto `dev`, so rebase open
branches after this adapter merges. Rebasing also moves the hook environment
from `AOE_CLAUDE_HOOK_*` to `AOE_AGENT_HOOK_*` and the records from
`.cache/claude-hook/` to `.cache/agent-hook/`.

`harness.sh` runs a cached `aoe-harness` binary built in the pinned
`aoeworld/rust-tools` image by `make agent-hook-build`, under the Git common
directory (`aoe-agent-hook/`, shared by worktrees, never committed). The judge
is built from `refs/remotes/origin/dev`, so a branch cannot change the rules that
judge it. The binary is keyed by what it is compiled from at that commit
(`crates/`, `gates/`, `fuzz/`, the root Cargo files and the toolchain file), so
a `dev` commit that changes any of them has a judge of its own, built when it is
needed (below), and any other commit reuses the judge. On a Mac with
`AOE_NATIVE_SHIP=1` the ship commands, never the hooks, run a judge the Mac compiles
from the same commit and keeps apart
([local development](local-development.md#shipping-from-the-mac-itself)). While `origin/dev` has no
runtime adapter yet, the judge is built from the checkout and labelled a
**non-authoritative bootstrap** at session start. The registry and limits are
always read from the checkout.

After installing a judge, the build runs `aoe-harness agent-prune` in the tool
image with the same `build.lock` still held. It keeps the installed judge and
the newest other judge of each of the 15 newest sets of rules, which branches
behind `dev` use ([local gates](local-gates.md)), removes `target/*/incremental`, and runs
`cargo clean` if the remaining target exceeds 2 GiB. Hook events never prune
while another session builds. The source export remains for inspection and is
replaced on the next build.

Hooks and light gates take any kept judge with the rules of `origin/dev`
(`crates/harness`, `gates`, `make`, the launcher), so a commit that only changes
the game compiles nothing for them; `exec` commands and `check-fixtures`, whose
loaders are the game's, want the judge of that very commit. When one has to be built, one crate at a time, the call does so only in
a calm moment. The newest kept judge stands in while the owner plays (a file
`~/.config/aoeworld/quiet`, or the one `AOE_QUIET_FILE` names, contains `OWNER-IS-PLAYING`), less than 5000 MB of
memory are free, another call is building, or a build failed within the last 30
minutes. It is linked under the missing judge's name, where checkouts with an
older launcher find it. `harness.sh build` always builds.

The first build takes a few minutes. If it fails (Docker down) and no judge is
kept, PreToolUse fails closed: every shell and edit call is refused until a person runs
`.agents/hooks/harness.sh build` in a terminal. Other events only report.

## Events

| Event | Does | Timeout |
|---|---|---|
| SessionStart | Context: checkout, branch, HEAD, merge base, judge, role, Git-hook status, last check-fast, `BLOCKED.md`, progress saved before compaction, the rules | 900 s |
| PreToolUse (shell and file-edit tools of each runtime) | Judges the call by role; a denial names what to do instead | 900 s (first build) |
| PostToolUse (file-edit tools) | Edit cadence on the one file: UTF-8, 500 lines, 14 code/config files per directory | 60 s |
| Stop, SubagentStop (pi: `agent_end`) | check-fast and the red-round rule | 1800 s |
| PreCompact | Saves `git status`, the last 8 commits and a red report for SessionStart | 60 s |

The hook reads at most 4 MiB of JSON and always exits 0. Unreadable, oversized or
mismatched PreToolUse input is denied.

## Roles

A role comes from `AOE_AGENT_ROLE` (set by the harness when it launches an
agent) and from Claude Code's `agent_type`, so each file in `.claude/agents/` is
named after its role. When both are set, the narrower role applies; an empty or
`main` value restricts nothing, and tester plus implementer together may write
nothing.

| Role | `agent_type` | May write | Git and GitHub |
|---|---|---|---|
| Main | absent | Everything except `.git/` and `.cache/agent-hook/` | Commit; publish with `make ship` |
| Tester | `tester` | Tests only: `tests.rs`, `tests/`, `*_tests.rs`, `*.spec.ts`, fixtures, `fuzz/` | Read only |
| Implementer | `implementer`, `coder` | Code, never a test | Read only |
| Reviewer | `reviewer`, `verifier`, `qa`, `Explore`, `Plan`, `claude-code-guide`, `reviewer-*`, `rv-*` | Nothing | Read only |
| Other | any other agent | Outside the protected classes | Commit; publish with `make ship` |

Every agent may also write temp directories, `.cache/tmp/` and
`.cache/agent-hook/BLOCKED.md`.

**Protected classes** are edited only by the main session, where a person is
present: harness policy (`crates/harness/`, `.agents/`, `.claude/`, `.codex/`,
`.dsh/`, `.pi/`, `make/`, `CLAUDE.md`, every `AGENTS.md`, `Makefile`, `docker/`,
`skills/`, `docs/adr/`, this page, the root Cargo, toolchain, deny and ignore
files), gates (`gates/`, `.github/`) and `baselines/`. `.github/CODEOWNERS` routes the same paths to a person.

## The Bash policy

The line is flattened into simple commands: pipes, lists, subshells (with their
own working directory), redirections, here-documents and `$(…)`/backtick/process
substitutions, each judged as a line of its own. `sh -c`, `env`, `timeout`,
`nice`, `nohup`, `exec`, `command`, `watch`, `xargs`, `find -exec` and
`rebase --exec` hand their command on to be judged in turn, up to 8 deep. `cd`
and `pushd` are followed; after a `cd` the policy cannot follow, relative paths
are refused to the three duties. Write targets are resolved through `~`, `..` and symlinks
(dangling ones too) and compared case-insensitively.

Nested lexer errors must not discard the enclosing command: the main session
allows an unparseable line. If a command or expansion body cannot be lexed,
recover its boundary with the integration lexer's balanced-span rule and judge
that source as a separate line. Backticks also judge their integration decoding
whenever it differs from Bash's, preserving stricter wrapper-script verdicts.
Double-quoted backticks unescape `\"`, and a final unquoted backslash is literal,
as in Bash. Unfinished ANSI-C quotes keep integration's EOF acceptance so that
earlier commands are still judged. The main-session regression corpus
pins integration verdicts and requires every pinned denial to remain denied.

Denied to **every role**:

- `sudo` and other privilege tools;
- host `cargo`, `rustc`, `rustfmt`, `npm`, `npx`, `wasm-bindgen` and similar:
  the denial names the Dockerized Make target;
- `--no-verify` in any spelling (`-n` on commit, abbreviations), `git -c`,
  `--config-env`, `--git-dir`/`--work-tree`, and git configuration that runs
  commands or loads files (aliases, pagers, editors, `core.hooksPath`,
  `include.*`, filters, textconv, credential helpers, `push.default`);
- `HOME`, `XDG_CONFIG_HOME`, `GH_CONFIG_DIR`, `MAKEFLAGS`, `GIT_CONFIG*`,
  `GIT_DIR` and other variables that reconfigure Git, gh or Make;
- `make -f/-e/-i/-t/-o/-W/--eval`, and overriding `SHELL`, `*_IMAGE`, `*_RUN`,
  `*_MOUNTS` or `GIT_*` on the Make command line;
- any `git push` or `send-pack` and `gh pr create`: work is published only by
  `make ship` ([shipping](shipping.md)); `update-ref` on `dev`, `main` or
  `release/*`, and force moving them (`branch -f`, `checkout -B`, `switch -C`);
- `gh pr merge`, approving a review, `gh pr update-branch`, repository,
  ruleset, secret, release and auth changes, gh aliases and extensions, and
  `gh api` writes to merges, refs, contents, branches, reviews, checks or
  GraphQL mutations;
- any write into `.git/`, the Git common directory or `.cache/agent-hook/`.

**No rule without a very strong reason** (the owner's rule, 28 December). A rule
names the harm it prevents, and one that only polices how a command is written
goes. Experiments and free-roaming work get a wall (a sandbox) around them, not
a list of allowed commands.

Denied to **every agent** in addition: the protected classes above, the
usual network clients (a list) and non-localhost `curl`/`wget`, `secret-tool`, Docker except read-only
subcommands, `git apply`/`am`, git configuration writes, Make targets that
belong to a person (`duel`, `hooks-install`, `bootstrap`, releases), `DUEL_*`
variables and Make variables other than `AOE_*`, `HARNESS_*`, `REVIEW_*`,
`SHIP_*`. A pattern is judged by the files it matches, a copied tree and `find -exec` by what
lies under the directory, `xargs` only reads or runs a script, and a tool the judge does not know is given no protected file. A name
only a script or a shell variable holds is not seen. Otherwise an agent without a duty uses the shell like the main session.

Denied to the **Tester, Implementer and Reviewer** in addition, because their
duty is judged by the files a command names: interpreters (`python`, `node`, `perl`…),
scripts or binaries run by path, `eval`, `source`, shells without `-c`,
computed command names and write targets, writes outside the checkout, its
worktrees and temp directories, links, patches, code-running environment variables
(`PAGER`, `EDITOR`, `GIT_SSH_COMMAND`, `LD_PRELOAD`, `PATH`…) unless set to a
no-op, sed `w`/`e` and awk redirection or `system()`, writers behind `xargs` or
`find -exec`, whole-tree unpacking or recursive copies into the checkout. Every other command
must be on a short read-mostly allow-list.

These three do not program the shell. The only shell state they may set is a
`NAME=value` prefix on a command (`FOO=1 make lint`) whose name is literal and
unprotected, plus the directory (`cd`, `pushd`) and a `for` loop over a literal,
unprotected name. Refused outright: builtins that assign, export or unset
variables or change options, functions, aliases, traps or command lookup
(`export`, `declare`, `typeset`, `local`, `readonly`, `unset`, `read`,
`mapfile`, `readarray`, `getopts`, `let`, `set`, `shopt`, `enable`, `hash`,
`alias`, `trap`, `eval`, `source`, `select`, `coproc`, function definitions);
`exec` in every form (it replaces the shell or keeps its redirections);
`printf` with options (`-v`) or a `%n` conversion; `wait` with options;
arithmetic `(( ))`, `$(( ))` and `$[ ]`; every parameter expansion except
`$NAME`, `${NAME}`, `$1`…`$9`, `$?`, `$$`, `$#`, `$@`, `$*` and their braced
forms (so no defaults, operators, `@P`/`@E`/`@Q` transforms, indirection,
substrings or pattern operations, which can assign or hide a command);
here-documents (`<<`, `<<-`, any delimiter) and here-strings (`<<<`), since
agents write files with their editor tools; backslash-newline line
continuations; `{name}>` redirections; and assignments that stand alone
(`NAME=value` with no command persists in the shell). Agents may also not set
`GNUMAKEFLAGS` or `MFLAGS`, as a prefix or a Make argument. None of this but
the last sentence binds other agents, and nothing of it the main session. `$(…)`, backticks and
`<(…)`/`>(…)` are judged as lines of their own. Quoted text is literal:
`echo '(( X=1 ))'` is allowed. Tester, Implementer and Reviewer
only read Git and GitHub, except testers and implementers may create an issue
through `make issue` using its bounded standard-input document (title, optional
labels line, blank line and body). They cannot pass `ISSUE_*` Make variables.
Reviewers cannot file issues; `make ship` files their findings later (#174).
The Reviewer runs checks, not `make fmt`.

## The stop rule

On Stop and SubagentStop the hook runs **check-fast**: the gates of
`gates/registry.json` with the `stop` cadence and `static: true` that the
change selects (working tree and untracked files against the merge base with
`$HARNESS_BASE`, default `origin/dev`; a missing base selects every suite).
The Tester runs only those that are also `edit` cadence, since its tests fail
on purpose; the Reviewer runs nothing. Gates run as written in the registry
(`make fmt-check`, `make lint`…) with their budgets; Docker gates are
UNAVAILABLE when `docker info` fails, which makes the run INCOMPLETE, never PASS.
A gate the build pool refuses (`build pool busy:`) is rerun for up to three
minutes, then UNAVAILABLE too: a busy pool is never a red round.

A fingerprint of HEAD, the merge base, `git diff HEAD --binary` and untracked
contents caches the result, so stopping again without a change reuses it.
Agents that stop together on one tree share a single run: the first holds
`.cache/agent-hook/run-full.lock` (`run-static.lock` for the Tester's subset)
while its gates run, and the others wait up to ten minutes, then read its
result or run their own if the tree changed meanwhile.
State lives in `.cache/agent-hook/state.json` under a file lock.
Every stop report starts with the tree it judged (time, HEAD, tree fingerprint: the same
fingerprint is the same tree), and each stop appends one line to
`.cache/agent-hook/stops.log`. Every agent role, the Tester included, may write `BLOCKED.md`.

- **Agents** are blocked with the report for 5 red rounds (counted per
  `session_id/agent_id`), then told to write `.cache/agent-hook/BLOCKED.md`
  as an evidence record of the task, attempts, failing gates, log paths and last
  green revision. Narrow the task into smaller testable tasks, file unfinished
  work with `make issue` and that evidence, preserve the evidence, and restore
  only this task's changes to the last green commit, preserving unrelated work.
  Rerun the focused gates and continue with `make next`. Roles without permission
  for recovery commands return the evidence to the main session to carry it out.
  A non-empty `BLOCKED.md` newer than the streak permits handoff with those same
  recovery instructions; the record requests no human intervention. Green clears
  the streak; a full green deletes `BLOCKED.md`. INCOMPLETE counts no round.
- **The main session** is blocked once per red change so it sees the report,
  then receives the same autonomous recovery instructions. It never waits for a
  person to resolve a red task. See [review splitting](review.md#when-reviews-do-not-converge).

check-fast is feedback, not the handoff gate: it runs the light checks only (format, structure,
architecture, documentation); clippy, `deny`, the wasm build and the unit tests run in CI
([local gates](local-gates.md)).

## Threat model and limits

The rules catch what coding agents realistically do (skipped steps, shortcuts,
weakened tests, edits outside their role, mistakes); such an escape through
ordinary commands or edits is a bug, reviewed at full severity. A deliberate,
contrived construction built to defeat them, by any agent, is a documented
limit, reported by reviewers at most as `minor` and backstopped by the Git
hooks, the adversarial review and CI. As in [ADR 0006](adr/0006-provider-neutral-harness.md), none
of this is a hostile same-user boundary:

- The policy reads shell text and the files commands name, never the code an
  interpreter or a Make target runs. The three duties may not run
  interpreters; the main session and other agents may.
- Role identity is `AOE_AGENT_ROLE` and Claude Code's `agent_type`, not an
  authenticated launcher identity. In-process subagents of Codex, dsh and pi are
  judged as the main session unless the harness launched them. Rust inline `#[cfg(test)]` modules inside production files are not
  separated by file ownership; keep tests in `tests.rs`/`tests/` modules.
- Hidden (sealed) tests and canaries for each rule are not built yet. The
  local test-first driver is `make duel`; it is not a sealed judge. `make ship` (per-commit evidence) and its review gate
  are described in [shipping](shipping.md) and [review](review.md).
- Read, Grep and Glob are not intercepted: nothing in the repository is secret
  from an agent.

Codex sessions the harness launches run with in-process sub-agents disabled
(`--disable multi_agent`). A sub-agent tree polls itself with `wait_agent` and each
poll re-reads a full context: on 2026-10-31 one goal with three sub-agents spent
about 800M input tokens in 8 hours, most of it queued for a heavy slot. Roles are
separate harness launches (`AOE_AGENT_ROLE`) instead.
