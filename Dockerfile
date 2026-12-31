FROM docker.io/node:24-slim AS ui-build

WORKDIR /app
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
# build arguments: where the UI finds the API and the package files, see README.md
ARG VITE_API_URL
ARG VITE_CDN_URL
RUN npm run build

#------------------------------------------------------------------------------#
FROM docker.io/rust:latest AS ruspk-build

ENV RUSTFLAGS="-C link-arg=-s"

WORKDIR /app

# Copy workspace Cargo files so --locked can use pinned deps
COPY Cargo.toml Cargo.lock ./
COPY server/ ./server/
# embedded into the binary for `ruspk migrate`
COPY migrations/ ./migrations/

RUN apt-get update && apt-get install -qy --no-install-recommends \
    clang llvm pkg-config libpq-dev && \
    rm -fr /var/cache/apt /var/lib/apt/lists && \
    cargo build --release --locked --manifest-path server/Cargo.toml && \
    strip --strip-all target/release/ruspk

#------------------------------------------------------------------------------#
FROM docker.io/ubuntu:26.04

WORKDIR /app

RUN apt-get update && apt-get install -qy --no-install-recommends \
    libpq5 bash curl gnupg && \
    rm -fr /tmp/* /var/tmp/* /var/cache/apt /var/lib/apt/lists /var/log/apt/* /var/log/*.log

COPY --from=ruspk-build /app/target/release/ruspk /usr/local/bin/ruspk
COPY entrypoint.sh /
COPY --from=ui-build /app/dist /usr/local/share/ruspk/ui

VOLUME /app

EXPOSE 8080

ENV UI_PATH=/usr/local/share/ruspk/ui
# ENV DATABASE_URL=file=database.sqlite
ENV DATABASE_URL=postgresql://ruspk:ruspk@localhost/ruspk

ENTRYPOINT ["/entrypoint.sh"]
