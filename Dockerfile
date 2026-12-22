# Builds and serves the Beatseam web app, plus (optionally) a small backend
# that exposes a Docker-mounted music library to it - see apps/server.
#
#   docker build -t beatseam .
#   docker run -p 8080:8080 -v ~/Music:/music/MyLibrary beatseam

FROM node:22-alpine AS build
RUN corepack enable && corepack prepare pnpm@11.22.0 --activate
WORKDIR /repo

# .dockerignore excludes .git, so scripts/generate-build-info.mjs (run via
# apps/web's prebuild hook) has no repo history to read `git rev-parse`/
# `git describe` from in here - docker-publish.yml passes the real commit
# and (for a version-tag push) version through these build args instead
# (see that script's GIT_COMMIT_OVERRIDE/GIT_VERSION_OVERRIDE checks).
ARG GIT_COMMIT=unknown
ENV GIT_COMMIT_OVERRIDE=$GIT_COMMIT
ARG GIT_VERSION=unknown
ENV GIT_VERSION_OVERRIDE=$GIT_VERSION

# Install first with only manifests + lockfile so this layer is cached
# whenever source changes but dependencies don't.
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml ./
COPY patches ./patches
# The workspace root's postinstall (scripts/generate-build-info.mjs) runs on
# every `pnpm install`, including this manifests-only layer - needs to be
# present before that command, not just after the full `COPY . .` below.
COPY scripts ./scripts
COPY apps/web/package.json apps/web/package.json
COPY apps/server/package.json apps/server/package.json
COPY apps/mobile/package.json apps/mobile/package.json
COPY packages/api/package.json packages/api/package.json
COPY packages/conformance/package.json packages/conformance/package.json
COPY packages/core/package.json packages/core/package.json
COPY packages/ui/package.json packages/ui/package.json
# --filter scopes this to @beatseam/web + @beatseam/server and their actual
# dependencies - apps/mobile's package.json is still present for correct
# workspace resolution against the lockfile, but its own dependencies
# (react-native, and transitively sqlite3 - a native module needing a
# node-gyp compile) are never installed. That compile was crashing QEMU
# outright under arm64 emulation ("qemu core dumped") during a cross-arch
# CI build - this image never runs apps/mobile, so there was never a
# reason to pay that cost (or carry that native-toolchain fragility) here.
RUN pnpm install --frozen-lockfile --filter @beatseam/web... --filter @beatseam/server...

COPY . .
RUN pnpm --filter @beatseam/web build
RUN pnpm --filter @beatseam/server build
# Trims apps/server/node_modules down to its own production dependencies
# (still symlinked to the shared pnpm store, so this is cheap).
RUN pnpm --filter @beatseam/server deploy --prod /out/server
RUN cp -r apps/web/dist /out/web

FROM node:22-alpine AS runtime
WORKDIR /app
# ffmpeg decodes tracks for loudness analysis (apps/server/src/scanner/ffmpegDecoder.ts).
RUN apk add --no-cache ffmpeg
ENV NODE_ENV=production
ENV BEATSEAM_LIBRARY_ROOT=/music
ENV BEATSEAM_WEB_DIST=/app/web
# Required at runtime, e.g. postgresql://beatseam:secret@postgres:5432/beatseam (see docker-compose.yml).
ENV DATABASE_URL=
COPY --from=build /out/server ./
COPY --from=build /out/web ./web
# The generated server secret key (and any future local state) lives here; keep it on a volume.
ENV BEATSEAM_DATA_DIR=/data
# Runs as the image's unprivileged "node" user. /data is created owned by it, so a new named volume
# inherits that; a bind-mounted data folder (or an old root-owned volume) must be made writable for uid 1000.
RUN mkdir -p /data && chown node:node /data
USER node
VOLUME ["/music", "/data"]
EXPOSE 8080
# Applies pending Prisma migrations (the prisma CLI is a production dependency
# for exactly this) before the server starts. DATABASE_URL must point at Postgres.
CMD ["sh", "-c", "node_modules/.bin/prisma migrate deploy && node dist/main.js"]
