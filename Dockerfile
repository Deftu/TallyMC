FROM node:24-alpine AS dashboard
WORKDIR /app/dashboard
RUN npm install --global pnpm@11.24.0
COPY dashboard/package.json dashboard/pnpm-lock.yaml dashboard/pnpm-workspace.yaml ./
COPY dashboard/vendor ./vendor
RUN pnpm install --frozen-lockfile
COPY dashboard ./
RUN pnpm build

FROM rust:1.98-slim-trixie AS server
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release --locked

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 tallymc
WORKDIR /app
COPY --from=server /app/target/release/tallymc /app/tallymc
COPY --from=dashboard /app/dashboard/build /app/dashboard/build
USER tallymc
ENV TALLYMC_BIND=0.0.0.0:8080 TALLYMC_STATIC_DIR=/app/dashboard/build
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s CMD curl -fsS http://127.0.0.1:8080/api/health || exit 1
CMD ["/app/tallymc"]
