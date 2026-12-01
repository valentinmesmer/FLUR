# syntax=docker/dockerfile:1.7
# SPDX-License-Identifier: MIT
#
# FLUR backend image. Build from the repository root:
#   docker build -f support/docker/backend.Dockerfile .

# bookworm: glibc matches gcr.io/distroless/cc-debian12
FROM rust:1-bookworm AS build
WORKDIR /src/backend
COPY backend/ ./
ENV SQLX_OFFLINE=true
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/backend/target \
    cargo build --release --locked -p flur-server \
 && install -D target/release/flur-server /out/flur-server

FROM gcr.io/distroless/cc-debian12:nonroot
LABEL org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.title="flur-backend"
COPY --from=build /out/flur-server /usr/local/bin/flur-server
USER nonroot:nonroot
EXPOSE 8080
# Migrations run at startup (DATABASE_MIGRATION_URL); configuration only via environment variables.
ENTRYPOINT ["/usr/local/bin/flur-server"]
