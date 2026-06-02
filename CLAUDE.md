# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What This Is

**ruspk** (synorepo-rs) — Rust reimplementation of [spkrepo](https://github.com/SynoCommunity/spkrepo), a Synology NAS package repository server. Serves package lists to Synology DSM via `GET /nas` and provides a REST admin API. The frontend is a Next.js admin UI.

## Commands

### Backend (Rust / Actix-Web)

```sh
# Run dev server (requires postgres running and DATABASE_URL in .env)
cargo run

# Watch mode
cargo watch -x run

# Build release
cargo build --release

# Lint
cargo fmt
cargo clippy

# Run with verbose logging
RUST_BACKTRACE=1 CACHE_TTL=0 RUST_LOG="warn,ruspk=trace,actix_web=info" cargo run

# Run with specific DB feature (default is postgres)
cargo build --no-default-features --features sqlite
cargo build --no-default-features --features mysql
```

### Database (Diesel)

```sh
# Install diesel CLI (postgres only)
cargo install diesel_cli --no-default-features --features postgres

# Run migrations
diesel migration --migration-dir migrations/postgres/ run

# Reset DB
psql -U postgres -d ruspk -f server/db/reset.sql && psql -U ruspk -d ruspk -f server/db/ruspk.sql

# Backup / restore
pg_dump -U ruspk ruspk > server/db/ruspk.sql
psql -U ruspk -d ruspk -f server/db/ruspk.sql
```

### Frontend (Next.js + Tailwind)

```sh
# Dev server
yarn --cwd frontend dev
# or from frontend/
yarn dev

# Build + export static
yarn --cwd frontend export -o dist

# Lint
yarn --cwd frontend lint
```

## Architecture

### Workspace layout

```
Cargo.toml          # workspace root (single member: server/)
server/             # Rust actix-web backend
  src/
    main.rs         # server setup, AppData, lazy_static env vars, TLS, route registration
    routes.rs       # /nas handler — Synology package list endpoint with evmap in-memory cache
    claims.rs       # JWT encode/decode (HS256)
    synopackagelist.rs  # core logic: build Synology-format package list JSON from DB
    filestorage.rs  # file upload handling (spk archives, icons, screenshots)
    utils.rs        # misc helpers
    api/            # REST API handlers (one file per resource)
      auth.rs       # POST /login, GET /api/profile, bearer token validator
      package.rs    # CRUD for packages
      build.rs      # CRUD for builds (links package version to architecture/firmware)
      version.rs    # CRUD for versions
      architecture.rs, firmware.rs, screenshot.rs, user.rs
    models/         # Diesel ORM structs + impl methods
      user.rs       # login(), bcrypt password check, API key auth
      package_pg.rs / package_mysql.rs / package_sqlite.rs  # DB-specific package queries
      ...
    schemas/        # Diesel-generated schema.rs, one per DB backend
      postgres/schema.rs
      mysql/schema.rs
      sqlite/schema.rs
migrations/
  postgres/         # Postgres migrations (primary supported backend)
  mysql/
  sqlite/
frontend/           # Next.js static export admin UI
  pages/            # Next.js file-based routing
  pages/admin/      # Admin CRUD pages
  components/       # Reusable UI components (table, modal, buttons, nav)
  utils.js          # API_URL, CDN constants, fetch helpers (fetchJson, postJson, postJsonForm)
```

### Key design points

**DB feature flags**: `DbId`, `Db64`, `Dbu32`, `Db8`, `Connection`, `DbPool` type aliases in `main.rs` resolve to different concrete types depending on which Cargo feature (`postgres`/`mysql`/`sqlite`) is compiled. The schema module is also selected via `#[path]` attributes. Default feature is `postgres`.

**Auth flow**: `POST /login` → bcrypt password check → JWT with role claims (`ROLE_ADMIN` etc.) → subsequent requests carry `Authorization: Bearer <token>` → `actix-web-httpauth` validator (`auth::validator`) decodes JWT and attaches permissions → `actix-web-grants` guards admin routes under `/api/`.

**Package list cache**: `evmap` (lock-free concurrent hashmap) caches serialized JSON responses keyed by `language+arch+build+channel+major+micro+minor`. TTL checked at read time against `CACHE_TTL` env var (default 600s). Set `CACHE_TTL=0` to disable caching in dev.

**PGP signing**: Optional. If `PGP_KEY_PATH` file exists at startup, server loads the key and includes a `keyrings` field in `/nas` responses so DSM can verify package signatures.

**Frontend API**: `frontend/utils.js` defines `API` (backend URL), `CDN`, `IMAGE_CDN` constants — change these for non-local deployments. Auth token stored in `localStorage` as `jwt`.

### ENV vars (`.env`)

Required: `DATABASE_URL`

Key optional: `LISTEN`, `PORT`, `URL` (CDN prefix for package files), `PGP_KEY_PATH`, `JWT_SECRET`, `JWT_EXPIRATION_HOURS`, `CACHE_TTL`, `STORAGE_TYPE`/`STORAGE_PATH`, `TLS_KEY`/`TLS_CERT`, SMTP settings for email.

See `.env.example` for full reference.
