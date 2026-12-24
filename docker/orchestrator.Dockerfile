FROM docker:29.10.2-cli@sha256:cc8dfc3346c62e18fef4a763004e6a4a09edbe23c2796b5a531bc416fea27439 AS dockercli
FROM aoeworld/rust-tools:1.99.1-sccache0.19.0-wasm0.2.128-p1
COPY --from=dockercli /usr/local/bin/docker /usr/local/bin/docker
# Valgrind: the real-map games count instructions in a Callgrind child (#1109 step 4b).
RUN apt-get update && apt-get install -y --no-install-recommends gh=2.23.0+dfsg1-1 valgrind \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /workspace
