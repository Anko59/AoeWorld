# Issues

Use `make next` for the open list and [choose work](planning.md) by priority.
The main session, testers and implementers can file an issue from standard input.

```sh
printf 'Measure the late game\nlabels: next, experiment, area:benchmark\n\nHow many orders finish per tick?\n' | make issue
```

The title can use up to 256 characters. The labels line is optional.
Leave a blank line before the body, which can use up to 60,000 characters
including the title fingerprint. The command targets the checkout's
`origin`. If an open issue has the same normalized title and matching
fingerprint, the harness comments there instead of creating a duplicate.

## CI on dev — one tracking issue

Check #1141 for CI failures on dev and links to the failing steps.
For nightly or repeated workflow failures, follow the run link in the
triage issue. Close the issue when the workflow recovers.
