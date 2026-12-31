# ruspk

A fast package server for Synology NAS devices, written in Rust. It is a drop-in
replacement for SynoCommunity's [spkrepo](https://github.com/SynoCommunity/spkrepo):
it uses the same database and gives devices the same answers.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/packages-dark.webp">
  <img src="docs/packages-light.webp" alt="List of packages in the web UI">
</picture>

- **Package Center:** package lists for DSM, compared with spkrepo for every architecture
- **Web UI:** find packages for your NAS, and manage packages, builds and users
- **Publishing:** upload with [spksrc](https://github.com/SynoCommunity/spksrc), sign
  packages, store them on disk or in S3-compatible storage
- **Accounts:** roles, registration, password reset, two-factor login
- **Statistics:** downloads from CDN logs

With a realistic mix of devices, ruspk answers about 18,000 requests per second and
spkrepo 1,400 on the same laptop. See the [benchmark](server/benchmark.md).

<details>
<summary>Screenshot of a package page</summary>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/package-dark.webp">
  <img src="docs/package-light.webp" alt="Page of a package in the web UI">
</picture>
</details>

## Install

### Docker

```sh
git clone https://github.com/publicarray/ruspk && cd ruspk
echo "JWT_SECRET=$(openssl rand -hex 64)" >> .env
docker compose up -d db
docker compose build ruspk
docker compose run --rm ruspk migrate
docker compose run --rm ruspk create-admin
docker compose up -d ruspk
```

Open <http://localhost:8080> and log in with the address and password you chose.
A new database has no packages, and only the architectures and DSM versions that
spkrepo starts with. Add newer ones in the web UI under Architecture and Firmware
before publishing for them.

`docker compose up -d` without a name also starts spkrepo on the same database, to
compare the two.

### From source

Needs PostgreSQL 15 or newer with an empty database, a current stable Rust, clang,
the PostgreSQL client library (`libpq-dev`), and Node.js 22.22 or newer for the web UI.

```sh
git clone https://github.com/publicarray/ruspk && cd ruspk
echo 'DATABASE_URL=postgresql://ruspk:ruspk@localhost/ruspk' > .env
echo "JWT_SECRET=$(openssl rand -hex 64)" >> .env
npm --prefix frontend ci && npm --prefix frontend run build
cargo build --release
target/release/ruspk migrate
target/release/ruspk create-admin
target/release/ruspk
```

## Configuration

Settings are environment variables or lines in `.env`. [`.env.example`](.env.example)
explains all of them. Docker only gets those listed in `docker-compose.yml`, so add
the others there.

| Setting | For |
|---|---|
| `DATABASE_URL` | PostgreSQL database, required |
| `LISTEN`, `PORT` | Address of the server, by default `127.0.0.1` and `8080` |
| `JWT_SECRET` | Long random value. Without it, logins and links in mails end when ruspk restarts |
| `PASSWORD_SALT` | spkrepo's `SECURITY_PASSWORD_SALT`. Set it before anyone sets a password if both use the same database |
| `URL` | Where devices download packages from, for example a CDN |
| `STORAGE_TYPE`, `STORAGE_PATH`, `STORAGE_S3_*` | Where package files are stored |
| `PGP_KEY_PATH` | Key to sign packages with |
| `CACHE_TTL`, `CACHE_SIZE_MB` | Cache for package lists |
| `CLIENT_IP_HEADER` | Behind a proxy. Otherwise all clients share one limit for logins and mails |
| `SMTP_*`, `PUBLIC_URL` | Mails to confirm addresses and reset passwords |
| `TURNSTILE_*` | Bot protection. Registration is closed without it, as in spkrepo |
| `TWO_FACTOR_REQUIRED` | Roles that have to use two-factor login |

Two settings are fixed when the web UI is built, as environment variables or Docker
build arguments:

- `VITE_CDN_URL`: where the UI gets packages, icons and screenshots from, by default
  `https://packages.synocommunity.com`. Set it to `/nas` for the files of ruspk itself.
- `VITE_API_URL`: address of ruspk, only needed to host the UI somewhere else.

## Accounts

`ruspk create-admin` creates an administrator, `ruspk create-user` a user without
roles. Administrators edit users, their roles and the maintainers of packages in the
web UI. New users who register confirm their address, then an administrator
activates them.

- **Forgotten password:** the login page sends a link if mail is set up. A reset also
  removes the API key, changing the password under Profile keeps it.
- **Two-factor login:** turn it on under Profile, it needs `JWT_SECRET`. Without phone
  and recovery codes, another administrator can turn it off, or
  `ruspk disable-2fa -u NAME` on the server. API keys, and a spkrepo on the same
  database, do not ask for codes.

## Using it

Add `http://<address>:8080/nas` to the package sources in Package Center, or ask for a
list yourself:

```sh
curl 'http://localhost:8080/nas?arch=88f628x&build=24922&major=6&minor=2&language=enu'
```

Developers publish with an API key from their profile:

```sh
curl -u "$API_KEY:" --data-binary @package.spk http://localhost:8080/api/packages
```

`ruspk ingest-logs [DIRECTORY]` turns CDN logs into download statistics. Run it
regularly, for example with cron.

## Upgrade

Make a backup, then run `migrate` with the new version before you start it:

```sh
docker exec ruspk_db pg_dump -U ruspk -Fc ruspk > ruspk.dump
docker compose build ruspk
docker compose run --rm ruspk migrate
docker compose up -d ruspk
```

This upgrades a database from any version of spkrepo or ruspk to that of spkrepo
0.9.7, completely or not at all. It does the same as spkrepo's `flask db upgrade` and
shares its version table, so both can use the same database. The only addition is a
column for two-factor login, which spkrepo ignores.

Coming from an old version, download statistics start again from zero, as in spkrepo.

### Upgrading PostgreSQL

`docker-compose.yml` uses PostgreSQL 18 with its data in `db-data-18`. Copy a database
of the previous PostgreSQL 15 setup (`db-data`) once, with the old container still
running:

```sh
docker compose stop ruspk spkrepo
docker exec ruspk_db pg_dump -U ruspk -Fc ruspk > ruspk.dump
docker compose up -d db    # replaces the container, db-data stays as it is
docker exec -i ruspk_db pg_restore -U ruspk -d ruspk --exit-on-error < ruspk.dump
docker compose run --rm ruspk migrate
```

## Web UI on Cloudflare Pages

ruspk serves the web UI itself. Pages can host a copy while ruspk runs elsewhere:

| Setting | Value |
|---|---|
| Production branch | `wip` |
| Framework preset | None |
| Root directory | `frontend` |
| Build command | `npm run build` |
| Build output directory | `dist` |
| Variable `VITE_API_URL` | HTTPS address of ruspk, for example `https://ruspk.example.com` |

Set `PUBLIC_URL` of ruspk to the address of the site, for the links in mails.

## Development

```sh
cargo run                        # server on :8080
npm --prefix frontend ci
npm --prefix frontend run dev    # web UI on :3000, uses the server on :8080

cargo test
cargo fmt && cargo clippy
npm --prefix frontend run lint
```

For more logs and no cache:
`RUST_BACKTRACE=1 CACHE_TTL=0 RUST_LOG="warn,ruspk=trace,actix_web=info" cargo run`

- [`server/tests/compat`](server/tests/compat/README.md) compares ruspk with a real spkrepo
- [`CLAUDE.md`](CLAUDE.md) describes the architecture
- [Package Center specifications](https://github.com/SynoCommunity/spksrc/wiki/Package-Center-specifications)

## License

[GPL-3.0](server/LICENSE)
