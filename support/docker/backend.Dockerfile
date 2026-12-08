# syntax=docker/dockerfile:1
# SPDX-License-Identifier: MIT
#
# FLUR backend image. Build from the repository root:
#   docker build -f support/docker/backend.Dockerfile .

# bookworm: glibc matches gcr.io/distroless/cc-debian12
# cargo-chef cooks the dependencies in their own layer, which buildx exports to the GHA cache
# (cache mounts are not exported); only changed workspace crates are rebuilt.
FROM lukemathwalker/cargo-chef:latest-rust-1-bookworm AS chef
WORKDIR /src/backend

FROM chef AS planner
COPY backend/ ./
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS build
COPY --from=planner /src/backend/recipe.json recipe.json
RUN cargo chef cook --release --locked -p flur-server --recipe-path recipe.json
COPY backend/ ./
RUN cargo build --release --locked -p flur-server \
 && install -D target/release/flur-server /out/flur-server

FROM gcr.io/distroless/cc-debian12:nonroot
LABEL org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.title="flur-backend"
COPY --from=build /out/flur-server /usr/local/bin/flur-server
USER nonroot:nonroot
EXPOSE 8080
# Migrations run at startup (DATABASE_MIGRATION_URL); configuration only via environment variables.
ENTRYPOINT ["/usr/local/bin/flur-server"]
