# Dependency updates

## Bot bump

The scheduled `make bump-sweep` runs trusted code from `dev`. It checks
Dependabot's authorship, repository, base, update type and files. Only patch
and minor updates confined to dependency manifests and lock files qualify.
It posts `harness/review` and arms auto-merge on the checked commit. CI's
`required` still has to pass. For other updates, check the change on a feature branch and [ship](shipping.md) it.
