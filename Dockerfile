# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# One image: the SvelteKit app is built, then baked in next to the Rust binary
# that serves it. No node, no nginx, no second container at runtime.
# ---------------------------------------------------------------------------

FROM node:22-bookworm-slim AS web
WORKDIR /web

# Dependencies first so a source-only change does not reinstall them.
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci

COPY frontend/ ./
# The build turns the release notes into the JSON the What's new page reads,
# and the script looks for them beside the frontend directory.
COPY RELEASE-NOTES.md /RELEASE-NOTES.md
# The brand (name, colours, wordmark face) is one file beside both halves.
COPY brand.json /brand.json
RUN npm run build


FROM rust:1-bookworm AS api
WORKDIR /src

# Prime the dependency layer with a stub crate, so editing src/ does not
# rebuild every crate in the tree.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir -p src \
	&& echo 'fn main() {}' > src/main.rs \
	&& touch src/lib.rs \
	&& cargo build --release \
	&& rm -rf src

COPY backend/ ./
# build.rs reads the brand from beside the crate, which here is /.
COPY brand.json /brand.json
# Cargo keys off mtime, and the stub above is newer than the real sources.
RUN touch src/main.rs src/lib.rs && cargo build --release --locked


FROM debian:bookworm-slim AS runtime

# tzdata, because the slim image has none and TZ=Europe/Brussels would quietly
# mean UTC in the logs and the scripts. Frog's own air times carry their zones
# inside the binary.
RUN apt-get update \
	&& apt-get install -y --no-install-recommends ca-certificates curl tzdata \
	&& rm -rf /var/lib/apt/lists/* \
	&& useradd --system --uid 10001 --create-home frog \
	&& mkdir -p /data && chown frog:frog /data

WORKDIR /app
COPY --from=api /src/target/release/frog /usr/local/bin/frog
COPY --from=web /web/build /app/static
# Only read: their fingerprint is compared with what the server's own copies
# record, so Administration can say when install.sh needs running again.
COPY deploy/*.sh /app/deploy/
COPY deploy/systemd/ /app/deploy/systemd/

ENV DATABASE_URL="sqlite:/data/frog.db?mode=rwc" \
	FROG_BIND="0.0.0.0:8080" \
	FROG_STATIC_DIR="/app/static" \
	FROG_REGION="BE" \
	FROG_LANGUAGE="en-US" \
	RUST_LOG="frog=info,tower_http=warn"

# glibc keeps an arena of memory per thread, up to eight a core, and hands
# little of a freed one back. Frog's threads come and go (pictures, SQLite's
# connections), and on 2026-12-26 its arenas held 600 MB with a 12 MB heap,
# in a container allowed 320: it swapped until every page took seconds, then
# was killed, three times in a day. Two arenas, and anything of 128 kB or
# more straight from the system, which takes it back the moment it is freed.
# It holds on a large machine too: memory Frog does not hold is memory the
# system keeps the database in, which is what makes the pages fast.
ENV MALLOC_ARENA_MAX="2" \
	MALLOC_MMAP_THRESHOLD_="131072"

# The SQLite file, the TMDB cache and every cached poster live here. This is
# the only thing worth backing up.
VOLUME ["/data"]
EXPOSE 8080
USER frog

HEALTHCHECK --interval=30s --timeout=4s --start-period=10s --retries=3 \
	CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1

CMD ["frog"]
