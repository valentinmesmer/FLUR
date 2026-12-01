# syntax=docker/dockerfile:1.7
# SPDX-License-Identifier: MIT
#
# FLUR frontend image (Next.js standalone, Bun only). Build from the repository root:
#   docker build -f support/docker/frontend.Dockerfile .
# No build-time configuration: the same image serves every operator, configuration is read from
# environment variables at runtime. Requires `output: "standalone"` in next.config.

FROM oven/bun:1 AS deps
WORKDIR /app
COPY frontend/package.json frontend/bun.lock* ./
RUN --mount=type=cache,target=/root/.bun/install/cache \
    bun install --frozen-lockfile

FROM oven/bun:1 AS build
WORKDIR /app
ENV NEXT_TELEMETRY_DISABLED=1
COPY --from=deps /app/node_modules ./node_modules
COPY frontend/ ./
RUN bun --bun run build \
 && mkdir -p public

# Runtime: Bun serves the standalone output; the image's built-in `bun` user is not root.
FROM oven/bun:1-slim
LABEL org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.title="flur-frontend"
WORKDIR /app
ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1 \
    HOSTNAME=0.0.0.0 \
    PORT=3000
COPY --from=build --chown=bun:bun /app/.next/standalone ./
COPY --from=build --chown=bun:bun /app/.next/static ./.next/static
COPY --from=build --chown=bun:bun /app/public ./public
USER bun
EXPOSE 3000
CMD ["bun", "--bun", "server.js"]
