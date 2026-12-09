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
the missing ones: the types Goal, Story, Task and Bug and the five fields
above. It never renames, edits or deletes a type, a field or an option; an
option missing from an existing field is printed for the owner to add.

## Next

`make next` prints the reship reminders, then the best ready issue and the
chain of its parents. Its reads are pinned to `origin`'s host, whatever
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
printf 'Breach rule for blocking buildings\nlabels: area:combat\ntype: Task\nparent: #1600\n\nWhat and why.\n' | make issue
```

## Take

`make take ISSUE=N` (main session) starts task N: it assigns the issue to the account `gh`
uses, sets its status In progress and prints the branch to work on,
`task/N-<a few words of the title>`. It refuses, and changes nothing, when the
issue is a Goal or Story, is blocked by an open issue, is assigned, or is
already In progress, In review or Done. Two sessions taking it at the same
moment both assign; each reads the assignees again, and one that is not alone
undoes its assignment and refuses before the status moves.

## Ship

`make ship SHIP_ISSUE=N` ends the description with `Closes #N`, so GitHub
closes the issue when the pull request merges and moves its status, and puts
`Issue: #N` in the merge commit's trailers. A game change without an issue is
not refused yet; that waits for the roadmap's move onto the tree.

## Migration

```sh
make roadmap-migrate    # dry run: writes .cache/planning/migration.md, creates nothing
```

It reads `docs/roadmap/*.md` (but `rules.md`) and `docs/roadmap.md` and lists
what the move onto the tree would open: candidate goals, one per area file
(the owner names and merges them), and one story per open row or playtest item
(PLANNED to Backlog, PARTIAL to Todo, IN FLIGHT to In progress with its
branch), with its area, source (playtest or owner-ask), playtest milestone and
the owner's words and evidence. Items no goal fits are listed for the
orchestrator to place. It says what it leaves out (done and dropped rows, the
standing rules, the merge journals) and what becomes of each label of today's
open issues. Applying it comes later, on the owner's word.

## Plans

An M or L Story gets a plan before its first Task ([docs/plans](plans/README.md)).
`make plan STORY=N` (main session) reads the Story in one query, refuses an
issue that is not an open Story, and writes `docs/plans/<N>-<slug>.md` from
[the template](plans/TEMPLATE.md), filled with the Story's title, link, parent
Goal, Size, Metric and body. It never overwrites a plan.

`make plan-review PLAN=docs/plans/<file>.md` (main session) checks the plan
first, without a model: the name `<N>-<slug>.md`, at most 150 lines, every
section of the template filled, dated Decision headings. It refuses a Story
with the label `plan-vetoed`. Then three reviewers, one lens each (player
experience, maintainability, performance and scale), read it blind and grade
it, and vote on each other's findings ([review](review.md#plan-review)). It
comments the verdict on the Story. On a pass (every lens 8/10 or more, no
blocking finding) it adds the label `plan-passed`; a failing re-review removes
it. The owner's veto is the label `plan-vetoed`. `make next` and `make take`
treat a Task under a Story with Size M or L and no `plan-passed`, or under any
Story with `plan-vetoed`, as not ready and say why.

`make ship SHIP_ISSUE=N` of a Task whose Story has a plan on `origin/dev`
(`docs/plans/<story>-*.md`) adds a reviewer, `plan-conformance`, to the code
review (not to closing reviews): the plan joins the task text, and an
unlisted deviation from it, in the pull request's For AI section, is a
`major` finding. When the tree cannot be read the review runs without it and
says so. `make plan-check`, and `make next` in the main session, comment the
plan's success measure on every open Story whose sub-issues are all closed,
once (label `success-check`), for someone to verify before closing it.

## Limits

- The tree reads at most 1,000 open issues and stops with an error above that.
- Statuses and repository issue fields are GitHub previews. An issue with no
  Priority field is ranked by its `priority:` labels, but a change in how GitHub
  answers the tree query stops `make next` with the error GitHub gives.
- `make next` reads the tree fresh each time (one query); other commands may
  use the ten-minute cache.
