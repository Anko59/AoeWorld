# Everything a guest of the AI tournament needs, for arm64 and x86-64: the game, a compiler and the league's own
# code. It runs without network on his computer (README.md); only the game's own server, which shows him a game, gets a port. Built by kit.yml in the guests' repository.
FROM rust:1.99.1-bookworm@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c AS built
# Game headers need Clang and the map worker links against GDAL.
RUN apt-get update && apt-get install -y --no-install-recommends libclang-dev valgrind libgdal-dev pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN VALGRIND_REQUESTS_VALGRIND_INCLUDE=/usr/include VALGRIND_REQUESTS_STRATEGY=strict cargo build --release --locked -p aoe-harness --bin aoe-harness && mkdir -p /league/code /league/engine \
 && strip -o /league/engine/aoe-harness target/release/aoe-harness && cp -r ai/league /league/code/
# Cache the public GeoNames extracts before the guest goes offline.
RUN cargo build --release --locked -p aoe-geodata --bin aoe-map-worker \
 && (AOE_GEODATA_CACHE=/league/geodata target/release/aoe-map-worker cities || echo "GeoNames unavailable, using invented names")
# A first AI compiled once: later ones only compile themselves. The crates it needs come with it.
WORKDIR /league/run/first
RUN mkdir -p src && cp /src/ai/league/template/src/*.rs src/ \
 && sed 's|@ENGINE@|/league/engine/src|' /src/ai/league/template/Cargo.toml.in > Cargo.toml \
 && mkdir -p /league/engine/src/web/interface \
 && cp -r /src/crates /src/Cargo.toml /src/Cargo.lock /league/engine/src/ \
 && (cd /src && cp --parents web/interface/menu/units.js web/interface/menu/buildings.js web/interface/menu/classes.js web/interface/hierarchy/titles.js /league/engine/src/) \
 && cp /src/Cargo.lock /league/engine/bot.lock && cp /src/Cargo.lock Cargo.lock \
 && CARGO_HOME=/league/engine/cargo CARGO_TARGET_DIR=/league/engine/target-0 cargo build --release \
 && rm -rf /league/run/first && chmod -R a+rwX /league

# The server and the page of the same version: a recorded game plays only on the version that made it.
FROM built AS page
WORKDIR /src
RUN rustup target add wasm32-unknown-unknown && cargo install --locked wasm-bindgen-cli --version 0.2.128
RUN target/release/aoe-harness assets browser-shaders \
 && cargo build --locked --profile wasm-release --target wasm32-unknown-unknown -p aoe-client \
 && wasm-bindgen --target web --remove-name-section --out-dir web/pkg --out-name aoe_client target/wasm32-unknown-unknown/wasm-release/aoe_client.wasm
RUN cargo build --release --locked -p aoe-server --bin aoe-server && mkdir /watch \
 && strip -o /watch/aoe-server target/release/aoe-server && cp -r web /watch/web && chmod -R a+rX /watch

FROM rust:1.99.1-slim-bookworm AS ranked
RUN apt-get update && apt-get install -y --no-install-recommends python3 && rm -rf /var/lib/apt/lists/*
# Whoever's files these are on the guest's computer, that user works here.
RUN mkdir -m 777 /league
COPY --from=built /league /league
ENV AOE_GEODATA_CACHE=/league/geodata AOE_LEAGUE_ROOT=/league AOE_LEAGUE_ALONE=1 PYTHONPATH=/league/code PYTHONDONTWRITEBYTECODE=1 HOME=/tmp
WORKDIR /kit
CMD ["python3", "-m", "league.guest.serve"]

FROM ranked AS scene
RUN apt-get update && apt-get install -y --no-install-recommends valgrind libc6-dbg && rm -rf /var/lib/apt/lists/*

FROM ranked
COPY --from=page /watch /league/watch
