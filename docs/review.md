# Independent review

Install and sign in to Claude Code where you run [ship](shipping.md).
Run `make review SHIP_TITLE='…' SHIP_BODY=/tmp/change.md` on a clean
commit for a read-only review without publishing.

Read the findings in the terminal. The review needs an explanation and a
score of at least 7/10 with no major or critical findings. Minor findings
appear as unverified suggestions on the pull request. Check each failure against the affected code, fix
confirmed defects, run focused tests and commit before shipping again.
File unrelated work with [make issue](issues.md) when useful.
