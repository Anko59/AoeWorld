# Independent review

Install and sign in to Codex or Claude Code where you run [ship](shipping.md).
Codex reviews where it is installed. `SHIP_REVIEWER=claude` asks Claude.
Run `make review SHIP_TITLE='…' SHIP_BODY=/tmp/change.md` on a clean
commit for a read-only review without publishing.

Read the findings in the terminal. The review needs an explanation and a
score of at least 7/10 with no major or critical findings. Minor findings
appear as unverified suggestions on the pull request. Check each failure against the affected code, fix
confirmed defects and commit before shipping again.
File unrelated work with [make issue](issues.md) when useful.
