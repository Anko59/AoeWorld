# Planning on GitHub

Owner, 2026-12-08: the roadmap out of git and onto GitHub, "as a hierarchy"
([#1544](https://github.com/Anko59/AoeWorld/issues/1544), step 3). The plan of
work is a tree of GitHub issues; agents read and write it through `make`
commands (`crates/harness/src/planning/`).

## The tree

| Type | What it is | Who opens or closes it |
|---|---|---|
| Goal | a direction the owner sets, with its success measure (a CI row, a playtest check, a stage of #978) | the owner, or the orchestrator on his word |
| Story | something the owner will notice when it is done, or a problem he raised, with his words | the session that files it, with a parent goal |
| Task | one pull request | from a plan, or directly under a small story |
| Bug | a defect with a way to reproduce it, under the story or goal it hurts | anyone |
| Experiment | a timeboxed question answered by code that may never merge ([Experiments](#experiments)) | anyone, under a Goal or Story |

Sub-issues make the tree; "blocked by" links order the work. Fields (on the
owner's account, visible to all): **Priority** (P0 to P3, the owner's
emphasis), **Area**, **Size** (S, M, L: M and L need a plan), **Source**
(playtest, owner-ask, agent, review-finding, nightly) and **Metric** (the row
of `gates/benchmark/rows.json` or the playtest check that says it worked).
Statuses are GitHub's: Backlog, Todo, In progress, In review, Done.

## Reading the tree

Every command reads the open issues in one paged GraphQL query (100 issues a
page, one point of the shared 5,000-an-hour quota each) with their type,
parent, status, assignees, labels, open blockers and field values, and keeps
the answer in `.cache/planning/tree.json` for ten minutes. No command walks the
tree issue by issue.

## Setup

```sh
make planning-setup                     # prints what is missing
make planning-setup PLANNING_APPLY=1    # creates it: main session, on the owner's word
```

It reads the repository's issue types and fields in one query and creates only
the missing ones: the types Goal, Story, Task, Bug and Experiment and the five fields
above. It never renames, edits or deletes a type, a field or an option; an
option missing from an existing field is printed for the owner to add.

## Next

`make next` prints the reship reminders, then the best ready issue and the
chain of its parents. It skips the dev-CI tracking issue and any candidate the staleness check
(see [Take](#take)) finds shipped work for, naming each skipped one (at most five are checked). Its reads are pinned to `origin`'s host, whatever
`GH_HOST` or `GH_REPO` say. Ready means an open Task or Bug (or an issue with no type
yet) that no open issue blocks, without the `blocked` label, and that nobody
has taken (no assignee, status not In progress, In review or Done). Order: work
under a story In progress first, then Priority (P0 first; the `priority:`
labels stand in until an issue has the field, unprioritised work between P2 and
P3), then the oldest.

## Filing

`make issue` (docs/issues.md) takes two more optional header lines after the
title: `type: Goal|Story|Task|Bug` and `parent: #N`. Before anything is opened
it checks, in one query, that the type exists and that the parent exists and
fits the tree: a Task or Bug (or an issue with no type) hangs under a Story or
a Goal, a Story under a Goal, a Goal under nothing. Once the issue is open it
sets the type and makes it a sub-issue of the parent. Running the same
document again finds the open issue, comments on it and places it again, so a
placement that failed after the issue opened is redone.

```sh
printf 'Breach rule for blocking buildings\narea: combat\ntype: Task\nparent: #1600\n\nWhat and why.\n' | make issue
```

## Story

`make story` files a Story under a Goal. The document is `make issue`'s: the
title, then header lines, a blank line and the body (the owner's words and the
evidence). `parent: #N` (a Goal), `area:` and `source:` are required,
`priority:` is optional; the values are the names of the Area, Source and
Priority options:

- `area:` simulation, movement, combat, economy, hierarchy, ai, interface,
  rendering, map, scale, harness, ci
- `source:` playtest, owner-ask, agent (review-finding and nightly are set by
  automation only)
- `priority:` P0, P1, P2, P3

The command sets the type Story, the fields and the status
Backlog, and refuses before anything is opened when the parent is not a Goal or
an option does not exist. Filing is `make issue`'s: running the same document
again finds the open issue and places it again (a status the issue already has
is kept).

```sh
printf 'Farms refill on their own\nparent: #1585\narea: economy\nsource: playtest\npriority: P1\n\nThe owner'"'"'s words.\n' | make story
```

A Source of `review-finding` or `nightly` is refused in the document: it picks
the follow-up lane, so the owner's session sets it on GitHub.

`make issue` takes the same `area:`, `source:`, `priority:` and `status:
Backlog|Todo` lines for any type.

## Health

`make roadmap-health` is the nightly gardener (the `roadmap-health` job of
`nightly.yml`, with the workflow token). It reads the tree in one query, with
the bodies and the branch and pull request activity of each issue, and edits
one issue titled `Roadmap health` in place (created once, type Task, no
parent; found by its exact title). It lists:

- Stories In progress with no open child and no change for 7 days;
- Stories whose body says `merged in #N: check` (check the ask, then close);
- Tasks and Bugs with no parent;
- Goals without a Metric;
- assigned or In progress Tasks and Bugs with no change, linked branch commit
  or closing pull request activity for 7 days;
- per Goal, the open Stories, Tasks and Bugs under it by status.

Its one write besides its own issue: a Story with at least one sub-issue, all of them
closed, is moved to Done and closed as completed, with a comment listing the children
(the merge that closed the last child cannot, GitHub closes no parent). It re-reads the Story
first and writes nothing for one already closed, so a rerun repeats nothing.

## Take

`make take ISSUE=N` (main session) starts task N: it assigns the issue to the account `gh`
uses, sets its status In progress and prints the branch to work on,
`task/N-<a few words of the title>`. It refuses, and changes nothing, when the
issue is a Goal or Story, is blocked by an open issue, is assigned, or is
already In progress, In review or Done. Two sessions taking it at the same
moment both assign; each reads the assignees again, and one that is not alone
undoes its assignment and refuses before the status moves. First it checks that the issue is not
done already (one request, no model; `make duel` runs it too, for an issue not yet taken): merged
pull requests since the issue was created that were shipped for it (linked,
and a description line `Closes #N`, `Refs #N`, `Fixes #N` or `Resolves #N`, which `SHIP_ISSUE=N`
writes; a shared title word is not a match), or a body saying `merged in #N: check`, make it
refuse and list them. Close
the issue if it is done, or rerun with `STILL_NEEDED='<what is left>'`: the text is posted on the
issue as a comment and the command goes on. `make next` and
`make take` print the duel command for the issue.

## Duel

Story, plan, plan review, then `make duel DUEL_ISSUE=<task>` per Task, then read the diff or
film it, then `make ship SHIP_ISSUE=<task>` ([shipping](shipping.md#tester-and-implementer-make-duel)).
The driver composes the task text: the issue title, the Task body, then the Story's title,
success measure and reviewed plan. It refuses a Story that needs a plan without a current
`plan-passed` (the hash check of [Plans](#plans)), a `plan-vetoed` Story, a Goal and a Story
with Tasks.

## Ship

`make ship SHIP_ISSUE=N` puts `Issue: #N` in the merge commit's trailers and ends the
description with `Closes #N`, so GitHub closes the issue when the pull request merges and
moves its status, for a Task, a Bug or a Story with no open sub-issue (one read of N). For a
Goal, an untyped issue or a Story with open children it writes `Refs #N`, so the
merge never closes a tree it only advances (give an untyped issue a type for the merge to close it). A change that edits game code, whatever its lane,
is refused without `SHIP_ISSUE=N`; `SHIP_ISSUE=none:<reason>` is accepted only for a change
without game code (harness, docs, a bump), and its reason goes in the For AI section.
The issue leads the code: ship refuses a branch with a commit written before its Task was
filed (a Bug may be fixed from code found before it was filed). Code written first was a prototype; record it as an Experiment and duel the Task on a
fresh branch. Only the branch's own commits count: those no other Task branch (`task/*`) on origin holds,
so a child stacked on an open parent is not judged by the parent's commits; a pushed prototype
branch does not hide them.

## Roadmap

```sh
make roadmap    # goals by priority, each with its measure, story counts and open stories
```

The roadmap is the tree; no roadmap file is kept in git. `make roadmap`
prints each Goal with its Metric and the count of its stories per status,
then its open stories, most advanced first (In progress, In review, Todo,
Backlog), with Area and done/total children. It reads the tree once (the
ten-minute cache) and ends with the number of open issues outside any goal.
A change to what is planned is a change to the issues: `make issue`,
`make take`, `make ship SHIP_ISSUE=N`.

The move from `docs/roadmap*` was applied on 2026-12-09 (#1544): 8 Goals,
103 Stories and their Tasks. The files are kept at the tag `roadmap-final`;
the standing rules that lived beside them are now [rules](rules.md).

## Lanes

A change that closes a Bug and adds at most 60 lines is the `small-fix` lane,
and one that closes an issue whose Source is `review-finding` is the
`follow-up` lane ([lanes](lanes.md#issue-lanes)): `make ship SHIP_ISSUE=N`
reads the issue's type and Source for it.

## Plans

An M or L Story gets a plan before its first Task ([docs/plans](plans/README.md)),
and the plan lives in the Story's issue body, not in git. `make plan STORY=N`
(main session) reads the Story in one query, refuses an issue that is not an
open Story or that has a plan, and writes [the template](plans/TEMPLATE.md),
filled with the Story's title, link, parent Goal, Size, Metric and body, under
`## Plan` between `<!-- plan:start -->` and `<!-- plan:end -->`, then prints
the issue URL. `PLAN_FILE=<path>` puts an agent-written plan there instead
(`PLAN_REPLACE=1` over an existing one).

`make plan-review STORY=N` (main session) checks the plan first, without a
model: at most 150 lines, every section of the template filled, dated Decision
headings. It refuses a Story with the label `plan-vetoed`. Then three
reviewers, one lens each (player experience, maintainability, performance and
scale), read it blind and grade it, and vote on each other's findings
([review](review.md#plan-review)). It comments the verdict, with the plan's
hash, on the Story. On a pass (every lens 8/10 or more, no blocking finding) it
adds the label `plan-passed`; a failing re-review removes it. The tree load
(`make next`, `make take`) drops `plan-passed` from a Story whose plan hash is
not the one in its latest passing verdict, so an edited plan needs a new
review. The owner's veto is the label `plan-vetoed`. `make next` and `make
take` treat a Task under a Story with Size M or L and no current
`plan-passed`, or under any Story with `plan-vetoed`, as not ready and say why.

Each Task line of a plan names its proving test (`Test: <name and what it asserts>`); the
plan check refuses a Task without one, and the duel's tester writes that test first.
A Task that replaces behaviour also names the existing tests pinning the old one
(`Replaces: \`formation::tests::waiting::old_test\``, its module path so that only that file's
test matches; a bare name matches in any file); the duel lets its tester rewrite or delete
those, and only those, also in the trim step, and the code review judges that change.
`make ship SHIP_ISSUE=N` of a Task whose Story has a plan in its body adds a
reviewer, `plan-conformance`, to the code review (not to closing reviews): the
plan joins the task text, and an unlisted deviation from it, in the pull
request's For AI section, is a `major` finding. When the tree cannot be read
the review runs without it and says so. `make plan-check`, and `make next` in
the main session, comment the plan's success measure on every open Story whose
sub-issues are all closed, once (label `success-check`), for someone to verify
before closing it. Decisions that outlive one Story still go to [adr](adr/index.md).

## Experiments

Owner, 2026-12-09: "trying code that won't necessarily merge, whose outputs can be decisions or reports".
An Experiment sits under a Goal or Story (`make story` takes `type: Experiment`; body from
[EXPERIMENT.md](plans/EXPERIMENT.md): Question, Hypothesis and expected size, Method, Timebox in hours,
Stop rule, Decisions possible). An M or L one needs a plan: `make plan` and `make plan-review` take it, with
one lens (performance and method) and the same `plan-passed` hash rule.

`make experiment ISSUE=N` takes it as `make take` does (staleness check included, no duel) and switches to
`exp/N-<slug>`; `make ship` refuses an `exp/` branch (`make review` does not). It measures locally
(`make save-replay-counter-check`: instructions per tick on the recorded save, before and after); the
branch is not pushed while it runs.

`make report ISSUE=N REPORT=<file> DECISION=adopt|reject|inconclusive [DECISION_TYPE=Story|Task]` checks the
sections Question, Result (numbers), Commit (the branch head), Evidence (path or URL) and Decision (begins
with the decision); refuses a dirty tree or a branch holding recordings, saves, files over 1 MiB or binaries
over 64 KiB anywhere in its history (the tag publishes every commit); pushes the tag `exp/N` through the
harness (the pre-push hook still runs); comments the report, decision first; closes the issue. Adopt files a
Task (default) under the same parent, or a Story under the Goal, with `Source: experiment #N`; it ships
like any game code, through a duel that may start from the tagged code. Inconclusive files a linked
follow-up Experiment. A decision that changes direction also gets an [ADR](adr/index.md). `make roadmap`
marks Experiments, `make next` ranks them like Tasks, `make roadmap-health` lists those past their Timebox
and adopted ones still Todo or Backlog after 7 days.

## Limits

- The tree reads at most 1,000 open issues and stops with an error above that.
- Statuses and repository issue fields are GitHub previews. An issue with no
  Priority field is ranked by its `priority:` labels, but a change in how GitHub
  answers the tree query stops `make next` with the error GitHub gives.
- `make next` reads the tree fresh each time (one query); other commands may
  use the ten-minute cache.
