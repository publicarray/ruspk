# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What This Is

**ruspk** (synorepo-rs) — Rust reimplementation of [spkrepo](https://github.com/SynoCommunity/spkrepo), a Synology NAS package repository server. Serves package lists to Synology DSM via `GET /nas` and provides a REST admin API. The frontend is a React single-page application that ruspk serves itself.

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

# Unit tests
cargo test

# Turn off two-factor login for a user
cargo run -- disable-2fa -u NAME

# Create or upgrade the database
cargo run -- migrate

# Create the first administrator (asks for what is missing)
cargo run -- create-admin [-u NAME] [-e ADDRESS] [-p PASSWORD]

# Turn CDN logs into download statistics (from S3, or from a directory)
cargo run -- ingest-logs [DIRECTORY]
```

`server/tests/compat/` compares ruspk with a real spkrepo on the same data. Run it after touching the catalog, uploads, build actions or accounts, and its `migrations.sh` after touching migrations.

### Database

The schema must stay identical to spkrepo's (now 0.9.7). `migrations/postgres` mirrors spkrepo's Alembic migrations one to one, is embedded in the binary and runs with `ruspk migrate` (or the Diesel CLI). Each migration checks and updates spkrepo's `alembic_version`, so it can run repeatedly and `flask db upgrade` stays interchangeable. When spkrepo adds a migration, add the same one here and update `REVISION` in `migrate.rs`; never add schema changes of our own. The only exception is the column `user.ruspk_two_factor`, whose migration has to stay valid for databases of any later revision.

```sh
# Reset DB
psql -U postgres -d ruspk -f server/db/reset.sql && psql -U ruspk -d ruspk -f server/db/ruspk.sql

# Backup / restore
pg_dump -U ruspk ruspk > server/db/ruspk.sql
psql -U ruspk -d ruspk -f server/db/ruspk.sql
```

### Frontend (Vite + React + Tailwind)

```sh
cd frontend && npm install

# Dev server on :3000, forwards API calls to ruspk on :8080 (or RUSPK_URL)
npm run dev

# Build to frontend/dist, where ruspk serves it from
npm run build

# Lint
npm run lint
```

## Architecture

### Workspace layout

```
Cargo.toml          # workspace root (single member: server/)
server/             # Rust actix-web backend
  src/
    main.rs         # server setup, AppData, lazy_static env vars, TLS, route registration
    catalog.rs      # GET|POST /nas: package list for devices, one SQL query per response
    cache.rs        # in-memory response cache (TTL, size limit, cleared on changes)
    headers.rs      # Cache-Control, content security policy and other headers of every response
    kernel.rs       # pure rules shared with spkrepo: versions, firmware, filenames, conflicts
    spk.rs          # parse, sign and unsign .spk archives
    upload.rs       # POST /api/packages: publish a build with an API key
    builds.rs       # admin actions: activate, sign, object storage, resync, delete
    admin.rs        # queries of the admin pages: lists, details, dashboard, charts
    cdn.rs          # purge moved and deleted files from Fastly
    cli.rs          # `ruspk create-admin` and `create-user`
    ui.rs           # serves the built web UI
    migrate.rs      # `ruspk migrate`: run the embedded migrations
    ingest.rs       # `ruspk ingest-logs`: CDN logs to download statistics
    password.rs     # hash and verify passwords like spkrepo
    two_factor.rs   # authenticator codes (TOTP), recovery codes, who needs them
    claims.rs       # JWTs for logins and links in mails (HS512)
    mail.rs         # send mail in the background
    ratelimit.rs    # requests per client for logins and mails
    filestorage.rs  # S3-compatible object storage
    utils.rs        # misc helpers
    api/            # REST API handlers (one file per resource)
      auth.rs       # POST /login, GET /api/profile, bearer token validator
      account.rs    # registration, confirmation, password reset and change
      package.rs    # CRUD for packages
      build.rs      # CRUD for builds (links package version to architecture/firmware)
      version.rs    # CRUD for versions
      architecture.rs, firmware.rs, screenshot.rs, user.rs
    models/         # Diesel ORM structs + impl methods
      user.rs       # Account (login, passwords, tokens) and User (admin list, roles)
      package_pg.rs  # package queries
      ...
    schemas/        # Diesel-generated schema.rs, one per DB backend
      postgres/schema.rs
      mysql/schema.rs
      sqlite/schema.rs
migrations/
  postgres/         # Postgres migrations (primary supported backend)
  mysql/
  sqlite/
frontend/           # web UI: public pages and admin
  src/main.jsx      # all routes
  src/api.js        # API client, login token, URLs of package files
  src/pages/        # one component per page, pages/admin/ needs a login
  src/components/   # layout, data-table (paginated admin lists), modal (form in a dialog), ...
```

### Key design points

**Database**: PostgreSQL only. The `mysql` and `sqlite` features and their files are leftovers that do not compile.

**Auth flow**: `POST /login` → password check → JWT with the username and `Account::session` → subsequent requests carry `Authorization: Bearer <token>` → `actix-web-httpauth` validator (`auth::validator`) loads the user, checks that they are active and the password has not changed, and attaches the current roles (`ROLE_ADMIN` etc.) → `actix-web-grants` guards admin routes under `/api/`.

**Package list cache**: `cache.rs` keeps gzipped responses for `CACHE_TTL` seconds (default 1800, 0 disables), at most `CACHE_SIZE_MB` (default 256); the oldest go first. Call `data.cache.clear()` after changing packages, versions or builds.

**Cache and security headers**: `headers.rs` adds them to every response that has none. Fastly keeps responses by address alone, so everything that is not known to be public gets `no-store, private`; new public routes must be added to `cache_control`. Package lists stay `public` for POST too, which Fastly also keeps. The content security policy forbids inline scripts and styles and other hosts than the CDN and Turnstile, `CONTENT_SECURITY_POLICY` replaces it.

**Accounts**: as in spkrepo, responses never tell whether an account exists, new accounts are inactive until an admin activates them, and registration is closed without Turnstile. Links in mails are signed tokens (`claims::LinkClaims`), because the schema has no place for them; `Account::reset_check` makes them work once. A reset also removes the API key, changing the password does not. Differences: ruspk refuses to activate unconfirmed accounts instead of refusing their login, and to remove the last active admin.

**Two-factor login**: optional, or required for the roles in `TWO_FACTOR_REQUIRED` (then `auth::authenticate` only allows the profile until it is on). `POST /login` answers 401 `two_factor_required` until it gets a `code`. The state is JSON in `user.ruspk_two_factor`: the secret is encrypted with a key from `JWT_SECRET`, recovery codes are hashed and work without it. `Account::use_code` replaces the state only if it has not changed, so codes work once. API keys and spkrepo do not ask for codes.

**Access**: deleting needs `admin`; managing all packages needs `package_admin`; `developer` is limited to packages the user maintains.

**PGP signing**: Optional. If `PGP_KEY_PATH` file exists at startup, server loads the key and includes a `keyrings` field in `/nas` responses so DSM can verify package signatures.

**Admin pages**: `GET /api/admin/{list}` and `/api/admin/{list}/{id}` serve all lists and details from `admin.rs`. Columns to sort by and filters are listed there; never put other text into the SQL. `$1` limits every query to the packages of a maintainer. The UI keeps page, order and filters in the address (`useList`).

**Web UI**: `ui.rs` serves `UI_PATH` (default `frontend/dist`) for everything that is neither a route nor a repository file. `GET /api/package?arch=` and `GET /api/package/{name}` have everything for the package pages. The chosen device is kept in the address and `localStorage` (`arch.js`); `data/syno-models.json` maps models to architectures and is copied from spkrepo. `/` is the UI without query parameters and the package list with them. New top-level pages must be added to `PAGES` in `ui.rs`. The UI uses the API of the same host unless built with `VITE_API_URL`; package files come from `VITE_CDN_URL`. The token is stored in `localStorage` as `jwt`.

### ENV vars (`.env`)

Required: `DATABASE_URL`

Key optional: `LISTEN`, `PORT`, `URL` (CDN prefix for package files), `PGP_KEY_PATH`, `JWT_SECRET`, `JWT_EXPIRATION_HOURS`, `CACHE_TTL`, `STORAGE_TYPE`/`STORAGE_PATH`, `TLS_KEY`/`TLS_CERT`, `SMTP_*` and `PUBLIC_URL` for mail, `TURNSTILE_*` for registration, `CLIENT_IP_HEADER` behind a proxy.

See `.env.example` for full reference.
