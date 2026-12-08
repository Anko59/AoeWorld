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

## Limits

- The tree reads at most 1,000 open issues and stops with an error above that.
- Statuses and repository issue fields are GitHub previews. An issue with no
  Priority field is ranked by its `priority:` labels, but a change in how GitHub
  answers the tree query stops `make next` with the error GitHub gives.
- `make next` reads the tree fresh each time (one query); other commands may
  use the ten-minute cache.
