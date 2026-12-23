FROM docker:29.10.1-cli@sha256:960ff7847fdf81be967b26b92fb38d89a2c887452d9c4e235e82b39737183967 AS dockercli
FROM aoeworld/rust-tools:1.99.1-sccache0.19.0-wasm0.2.128-p1
COPY --from=dockercli /usr/local/bin/docker /usr/local/bin/docker
# Valgrind: the real-map games count instructions in a Callgrind child (#1109 step 4b).
RUN apt-get update && apt-get install -y --no-install-recommends gh=2.23.0+dfsg1-1 valgrind \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /workspace
