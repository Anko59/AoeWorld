# Everything a guest of the AI tournament needs, for arm64 and x86-64: the game, a compiler and the league's own
# code. It runs without network on his computer (README.md). Built by kit.yml in the guests' repository.
FROM rust:1.99.1-bookworm@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c AS built
# One of the game's build scripts reads C headers with clang.
RUN apt-get update && apt-get install -y --no-install-recommends libclang-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p aoe-harness --bin aoe-harness && mkdir -p /league/code /league/engine \
 && strip -o /league/engine/aoe-harness target/release/aoe-harness && cp -r ai/league /league/code/
# A first AI compiled once: later ones only compile themselves. The crates it needs come with it.
WORKDIR /league/run/first
RUN mkdir -p src && cp /src/ai/league/template/src/*.rs src/ \
 && sed 's|@ENGINE@|/league/engine/src|' /src/ai/league/template/Cargo.toml.in > Cargo.toml \
 && mkdir -p /league/engine/src/web/interface \
 && cp -r /src/crates /src/Cargo.toml /src/Cargo.lock /league/engine/src/ \
 && (cd /src && cp --parents web/interface/menu/units.js web/interface/hierarchy/titles.js /league/engine/src/) \
 && cp /src/Cargo.lock /league/engine/bot.lock && cp /src/Cargo.lock Cargo.lock \
 && CARGO_HOME=/league/engine/cargo CARGO_TARGET_DIR=/league/engine/target-0 cargo build --release \
 && rm -rf /league/run/first && chmod -R a+rwX /league

FROM rust:1.99.1-slim-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends python3 && rm -rf /var/lib/apt/lists/*
# Whoever's files these are on the guest's computer, that user works here.
RUN mkdir -m 777 /league
COPY --from=built /league /league
ENV AOE_LEAGUE_ROOT=/league AOE_LEAGUE_ALONE=1 PYTHONPATH=/league/code PYTHONDONTWRITEBYTECODE=1 HOME=/tmp
WORKDIR /kit
CMD ["python3", "-m", "league.guest.serve"]
