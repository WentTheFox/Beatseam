# The Beatseam server (crates/beatseam-server) with the web app (apps/web), serving a mounted music library.
#
#   docker build -t beatseam .
#   docker run -p 8080:8080 -e DATABASE_URL=postgresql://... -v ~/Music:/music/MyLibrary -v beatseam-data:/data beatseam
#
# Dockerfile.node builds the earlier TypeScript server over the same database and volumes.

FROM node:22-alpine AS web
RUN corepack enable && corepack prepare pnpm@11.22.0 --activate
WORKDIR /repo

# .dockerignore leaves out .git, so the build info comes in as build arguments (see scripts/generate-build-info.mjs).
ARG GIT_COMMIT=unknown
ENV GIT_COMMIT_OVERRIDE=$GIT_COMMIT
ARG GIT_VERSION=unknown
ENV GIT_VERSION_OVERRIDE=$GIT_VERSION

# Manifests first, so dependencies are only reinstalled when they change.
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml ./
COPY patches ./patches
COPY scripts ./scripts
COPY apps/web/package.json apps/web/package.json
COPY apps/web-shell/package.json apps/web-shell/package.json
COPY apps/server/package.json apps/server/package.json
COPY apps/mobile/package.json apps/mobile/package.json
COPY packages/api/package.json packages/api/package.json
COPY packages/conformance/package.json packages/conformance/package.json
COPY packages/core/package.json packages/core/package.json
COPY packages/ui/package.json packages/ui/package.json
# The server is filtered in for the two browser libraries its account pages use.
RUN pnpm install --frozen-lockfile --filter @beatseam/web... --filter @beatseam/server...

COPY . .
RUN pnpm --filter @beatseam/web build
# What crates/beatseam-server/build.rs reads from node_modules.
RUN mkdir -p /assets/node_modules/.pnpm \
  && cp -r node_modules/.pnpm/@simplewebauthn+browser@* node_modules/.pnpm/qrcode-generator@* /assets/node_modules/.pnpm/

FROM rust:1-bookworm AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# The whole workspace has to be there for Cargo to read it, though only the server is built.
COPY crates ./crates
COPY spikes ./spikes
# Compiled into the server: the database migrations and the account pages.
COPY apps/server/prisma/migrations ./apps/server/prisma/migrations
COPY apps/server/public ./apps/server/public
COPY --from=web /assets/node_modules ./node_modules
RUN cargo build --release --locked -p beatseam-server

FROM debian:bookworm-slim AS runtime
# ffmpeg decodes what the built-in decoders can't; the certificates are for calls to Last.fm.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates ffmpeg && rm -rf /var/lib/apt/lists/*
# The same user id as the TypeScript image's "node", so an existing data volume stays readable.
RUN useradd --uid 1000 --user-group --no-create-home beatseam
WORKDIR /app
COPY --from=server /src/target/release/beatseam-server /usr/local/bin/beatseam-server
COPY --from=web /repo/apps/web/dist ./web
RUN mkdir -p /data /app/storage && chown beatseam:beatseam /data /app/storage
ENV APP_ENV=production
ENV SERVER_HOST=0.0.0.0
ENV BEATSEAM_LIBRARY_ROOT=/music
ENV BEATSEAM_WEB_DIST=/app/web
# The generated server secret key lives here; keep it on a volume.
ENV BEATSEAM_DATA_DIR=/data
# Required at runtime, e.g. postgresql://beatseam:secret@postgres:5432/beatseam (see docker-compose.yml).
ENV DATABASE_URL=
USER beatseam
VOLUME ["/music", "/data"]
EXPOSE 8080
# Brings the database up to date, then serves. PORT is what the TypeScript server called SERVER_PORT.
CMD ["sh", "-c", "export SERVER_PORT=\"${SERVER_PORT:-${PORT:-8080}}\"; beatseam-server migrate --force && exec beatseam-server"]
