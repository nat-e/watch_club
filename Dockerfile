# syntax=docker/dockerfile:1
# The image self-hosters run: the server, with the web app built into it.

ARG NODE_VERSION=26.12.1
ARG RUST_VERSION=1.99.1
ARG DEBIAN_VERSION=trixie
ARG MISE_VERSION=2026.12.18
# renovate: datasource=npm depName=pnpm
ARG PNPM_VERSION=11.12.0

FROM jdxcode/mise:${MISE_VERSION} AS mise

# ffmpeg and ffprobe from the conda-forge build that mise.lock pins, as in development and CI. The
# final image keeps their folder, whose path mise names
FROM debian:${DEBIAN_VERSION}-slim AS ffmpeg
COPY --from=mise /usr/local/bin/mise /usr/local/bin/mise
COPY --from=mise /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
ENV MISE_DATA_DIR=/opt/mise
WORKDIR /tools
COPY mise.toml mise.lock ./
# mise.toml loads the Git-ignored .env of a worktree, which the image doesn't have
RUN touch .env \
    && mise trust mise.toml \
    && mise install --locked conda:ffmpeg \
    && ln -s "$(mise bin-paths conda:ffmpeg)" /opt/mise/ffmpeg-bin \
    && rm -rf /opt/mise/conda-packages

# The web app, built from the workspace packages it uses
FROM node:${NODE_VERSION}-${DEBIAN_VERSION}-slim AS web
ARG PNPM_VERSION
RUN npm install --global pnpm@${PNPM_VERSION}
WORKDIR /app
# The manifests first, so code changes don't reinstall the dependencies
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
# pnpm checks every patch of pnpm-workspace.yaml, even those of packages the web app doesn't use
COPY patches patches
COPY apps/web/package.json apps/web/
COPY packages/api/package.json packages/api/
COPY packages/core/package.json packages/core/
# No dependency runs install scripts, see pnpm-workspace.yaml. The root's generates the harness files,
# which the image doesn't need, with uv, which it lacks
RUN pnpm install --frozen-lockfile --filter web... --ignore-scripts
COPY tsconfig.base.json ./
COPY packages packages
COPY apps/web apps/web
RUN pnpm --filter @watchclub/api generate:client && pnpm --filter web build

# The server, which embeds the web app
FROM rust:${RUST_VERSION}-slim-${DEBIAN_VERSION} AS server
WORKDIR /app/apps/server
# The dependencies first, with an empty server, so code changes don't compile them again
COPY apps/server/Cargo.toml apps/server/Cargo.lock ./
# Cargo reads every member of the workspace, even the tests' macros, which it doesn't compile
COPY apps/server/test-macros test-macros
# The default features are only for development, see Cargo.toml. Cargo compares dates, and could take
# the empty server for the real one if it stayed
RUN mkdir src \
    && touch src/lib.rs \
    && echo 'fn main() {}' > src/main.rs \
    && cargo build --release --locked --no-default-features --bin watch_club \
    && cargo clean --release --locked --package watch_club
COPY apps/server ./
COPY --from=web /app/apps/web/dist /app/apps/web/dist
# The SQLx macros check queries against .sqlx, as no database runs here
ENV SQLX_OFFLINE=true
# Without target, whose dependencies an earlier layer keeps, CI only caches the binary in this one
RUN cargo build --release --locked --no-default-features --bin watch_club \
    && cp target/release/watch_club /usr/local/bin/ \
    && rm -rf target

FROM debian:${DEBIAN_VERSION}-slim
# tini reaps the processes the server starts, such as ffprobe
RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates curl tini \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server /usr/local/bin/watch_club /usr/local/bin/
COPY --from=ffmpeg /opt/mise /opt/mise
ENV PATH="/opt/mise/ffmpeg-bin:${PATH}"
# The pieces of video the Player streams, which a volume gives room to, see docs/playback/streaming.md
ENV CACHE_DIR=/cache
RUN mkdir /cache && chown nobody /cache
VOLUME /cache
# The files WatchClub keeps for good, such as Profile Pictures and Thumbnails
ENV DATA_DIR=/data
RUN mkdir /data && chown nobody /data
VOLUME /data
# Whether users can request any content, rather than only works in the US public domain or under a
# Creative Commons license
ENV ALLOW_REQUEST_ALL_CONTENT=false
USER nobody
ENV PORT=4000
EXPOSE 4000
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --start-interval=2s \
    CMD curl --fail --silent "http://localhost:${PORT}/api/health" || exit 1
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["watch_club"]
