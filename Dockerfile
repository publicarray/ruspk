FROM docker.io/rust:latest AS ruspk-build

ENV RUSTFLAGS="-C link-arg=-s"

WORKDIR /app

# Copy workspace Cargo files so --locked can use pinned deps
COPY Cargo.toml Cargo.lock ./
COPY server/ ./server/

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

VOLUME /app

EXPOSE 8080

# ENV DATABASE_URL=file=database.sqlite
ENV DATABASE_URL=postgresql://ruspk:ruspk@localhost/ruspk

ENTRYPOINT ["/entrypoint.sh"]
