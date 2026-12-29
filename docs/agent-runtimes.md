# Agent runtimes

Run the CLI in a checkout with `origin/dev` fetched. Run `make hooks-install`
and `make hooks-check` before committing. For a cold judge build use
`.agents/hooks/harness.sh build`.

## Setting up each runtime

- **Claude Code:** nothing to do; `.claude/settings.json` is committed.
- **Codex:** trust the project once (`/hooks` review). Codex reads `.codex/` from
  the **main repository root**, not from a linked worktree, so interactive
  sessions in a worktree are judged only once the main checkout has `.codex/`.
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

## Delegating

When launching a process, set `AOE_AGENT_ROLE=reviewer` for read-only
review, `tester` for tests or `implementer` for production code.
Codex and DeepSeek do not supply a subagent type to these hooks. Without
a role, a process may have the main session's rights.

Never expose a credential or bypass a hook. Publish through [ship](shipping.md).
The judge checks supported tool calls. Shell inspection cannot confine
arbitrary programs. Run guest AIs in the [league sandbox](ai-league.md).
See [credentials](credentials.md) and [local gates](local-gates.md).
