# What a CI job prepares

Only `dev-artifacts` runs `make bootstrap`. Every other job runs its goal, and each goal builds the
images it needs as prerequisites. `make bootstrap` also pulls the browser image, installs the npm
packages and installs git hooks, which no `static` leg or performance job uses: it cost 163 to 242 s
in nine jobs of every run (measurements: [#1126](https://github.com/Anko59/AoeWorld/pull/1126)).

The filter and aggregate use runner tools. The warm job builds the harness for the
current tree and shares it with the other jobs. See [CI caches](ci-cache.md).

Batched pushes to dev publish the browser numbers in the `performance-report` artifact.
The game jobs compare each batch against the last successful push. Each stage checks out
without credentials, builds in a container without a token and removes the token from
the environment of the games. The join checks for faults. Neither job needs permission
to write PR comments. See [game score](scale/game-score.md#in-ci).
