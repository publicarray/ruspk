# Synorepo-rs

[![ruspk's current version badge](https://img.shields.io/crates/v/ruspk.svg)](https://crates.io/crates/ruspk)

synorepo-rs is a super fast synology repository server. It uses the existing database structure from [spkrepo](https://github.com/SynoCommunity/spkrepo)

Only postgres is supported at the moment.

## Install

```sh
# cargo install ruspk
echo 'DATABASE_URL=postgresql://user:pass@localhost/dbname' > .env
ruspk migrate
ruspk
```

### Upgrading

Make a backup, then run `ruspk migrate` with the new version:

```sh
pg_dump -Fc -U ruspk ruspk > ruspk.dump
ruspk migrate
# Docker: docker compose run --rm ruspk migrate
```

It creates a new database or upgrades an existing one, from any version of
spkrepo or ruspk, to the schema of spkrepo 0.9.7. Either everything is applied or
nothing. It does the same as spkrepo's `flask db upgrade` and shares its version
table, so both can use the same database. `diesel migration --migration-dir
migrations/postgres/ run` works too. PostgreSQL 15 or newer is required.

As in spkrepo, the old `download` table (one row per download) is dropped and
download statistics start again from zero. `build.size` is emptied too: it held
the extracted size, and is now the size of the package file.

### Upgrading PostgreSQL (Docker)

`docker-compose.yml` uses PostgreSQL 18 with its data in `db-data-18`. A database
from the previous PostgreSQL 15 setup (`db-data`) has to be copied over once.
With the old container still running:

```sh
docker compose stop ruspk spkrepo
docker exec ruspk_db pg_dump -U ruspk -Fc ruspk > ruspk.dump
docker compose up -d db    # replaces the container, db-data stays as it is
docker exec -i ruspk_db pg_restore -U ruspk -d ruspk --exit-on-error < ruspk.dump
docker compose run --rm ruspk migrate
```

Only the `postgres` feature is supported.

### Quick start

```sh
# arch
sudo pacman -S postgresql git rustup
rustup default stable
# ubuntu
sudo apt install postgresql postgresql-contrib libpq-dev git cargo clang llvm pkg-config nettle-dev socat
curl https://get.acme.sh | sh -s email=email@example.com

fish_add_path /home/seb/.cargo/bin
git clone https://github.com/publicarray/ruspk && cd ruspk
sudo su - postgres -c "initdb --locale en_US.UTF-8 -D '/var/lib/postgres/data"
sudo systemctl enable --now postgresql
#journalctl -xeu postgresql.service

#createuser -U postgres -P ruspk
#createdb ruspk -U postgres

#psql -U postgres
sudo -u postgres psql
create database ruspk;
create user ruspk with encrypted password 'ruspk';
grant all privileges on database ruspk to ruspk;
ALTER DATABASE ruspk OWNER TO ruspk;
GRANT USAGE, CREATE ON SCHEMA PUBLIC TO ruspk;
exit
#psql -U ruspk

echo 'DATABASE_URL=postgresql://ruspk:ruspk@localhost/ruspk' > .env
cargo run -- migrate
cargo install cargo-watch
cargo watch -x run
#& cargo run
npm --prefix frontend install
npm --prefix frontend run dev # http://localhost:3000

```
### Web UI

ruspk serves the web UI at `/`, on the same port as the package list for devices.
Docker images include it. Otherwise build it once (Node.js 22.22 or newer):

```sh
npm --prefix frontend ci && npm --prefix frontend run build
```

ruspk looks for it in `UI_PATH`, by default `frontend/dist`. Set `JWT_SECRET` to a
long random value to keep users logged in when ruspk restarts.

Settings for the build, as environment variables or Docker build arguments:

- `VITE_CDN_URL`: where packages, icons and screenshots are downloaded from, by
  default `https://packages.synocommunity.com`. Set it to `/nas` to use the files
  of ruspk itself.
- `VITE_API_URL`: the URL of ruspk, only needed to host the UI somewhere else.

#### Cloudflare Pages

Pages can host the UI while ruspk runs elsewhere. Settings of the Pages project:

| Setting | Value |
|---|---|
| Production branch | `wip` |
| Framework preset | None |
| Root directory | `frontend` |
| Build command | `npm run build` |
| Build output directory | `dist` |
| Variable `VITE_API_URL` | HTTPS address of ruspk, for example `https://ruspk.example.com` |

The Node.js version comes from `frontend/.node-version`. Remove the compatibility
flag `nodejs_compat` if it is set, only the previous Next.js version needed it.
Set `PUBLIC_URL` of ruspk to the address of the site, for the links in mails.

### Accounts

Create the first administrator on the command line. It asks for a name, an
address and a password (`create-user` does the same without roles):

```sh
ruspk create-admin
# Docker: docker compose run --rm ruspk create-admin
```

Administrators edit users, their roles and the maintainers of packages in the web
UI. Everyone can change their own password under Profile.

- **Resetting passwords** needs `SMTP_SERVER`, `SMTP_FROM` and `PUBLIC_URL`.
  A reset also removes the API key, a password change under Profile keeps it.
- **Two-factor login** with an authenticator app can be turned on under Profile. It
  needs `JWT_SECRET`, and `ruspk migrate` for its column in the database. Set
  `TWO_FACTOR_REQUIRED=admin` (or `all`) to make it mandatory. Without phone and
  recovery codes, another administrator can turn it off, or `ruspk disable-2fa -u NAME`
  on the server. API keys and a spkrepo on the same database do not ask for codes.
- **Registration** also needs a [Turnstile](https://developers.cloudflare.com/turnstile/)
  widget (`TURNSTILE_SITE_KEY`, `TURNSTILE_SECRET_KEY`) and is closed without one,
  as in spkrepo. New users confirm their address, then an administrator activates
  them.
- Set `JWT_SECRET`, or links in mails stop working when ruspk restarts.
- Set `PASSWORD_SALT` to spkrepo's `SECURITY_PASSWORD_SALT` before anyone sets a
  password if both use the same database.
- Behind a proxy, set `CLIENT_IP_HEADER`. Otherwise all clients share one limit of
  20 logins per minute and 10 mails per hour.

See `.env.example` for all settings.

### Test the API

```sh
# NAS package list request
curl -sv 'http://127.0.0.1:8080/nas?package_update_channel=beta&unique=synology_apollolake_418play&build=24922&language=enu&major=6&micro=2&arch=apollolake&minor=2&timezone=Melbourne&nano=4' | jq

# upload new package (wip)
http --verify=no --ignore-stdin --auth $PUBLISH_API_KEY: POST $PUBLISH_URL/packages @$SPK_FILE_NAME
```

## Configuration (`.env` file)

```env
## Log levels for each component
# RUST_LOG="ruspk=info,actix_web=info,actix_server=info"
## Or generic
RUST_LOG="info"
## For web server logs set one of
# RUST_LOG="info"
# RUST_LOG="actix_web=info"
## For verbose logs
# RUST_LOG="trace"

## Database connection
# DATABASE_URL=file:db/database.sqlite
# DATABASE_URL=mysql://user:pass@localhost/dbname
# DATABASE_URL=postgresql://user:pass@localhost/dbname

## IP address to Bind to and listen for connections
LISTEN=0.0.0.0

## Port to Bind to and listen for connections
PORT=80

## URL to prepend for spk archive, icon and screenshot files
URL=https://packages.synocommunity.com

## Public key to advertise for signed packages
PUBLIC_KEY_FILE=pubkey.pem

## Time in seconds to allow stale responses to be served from memory cache
CACHE_TTL=600
```

# Dev Guides

<https://diesel.rs/>

<https://actix.rs/>

<https://yew.rs/>

<https://github.com/SynoCommunity/spksrc/wiki/Package-Center-specifications>

<http://spkrepo.readthedocs.org/>

## Backup and restore database

```sh
cd server/db
pg_dump -U ruspk ruspk > ruspk.sql
psql -U ruspk -d ruspk -f ruspk.sql
```

Upgrade Database

```sh
paru -S postgresql-12-upgrade

sudo systemctl stop postgresql
sudo mv /var/lib/postgres/data /var/lib/postgres/olddata
sudo mkdir /var/lib/postgres/data
sudo chown postgres:postgres /var/lib/postgres/data
sudo su postgres
[postgres]$ initdb -D /var/lib/postgres/data
[postgres]$ /opt/pgsql-13/bin/pg_ctl -D /var/lib/postgres/olddata/ start
# sudo cp /usr/lib/postgresql/postgis-3.so /opt/pgsql-13/lib/ # Only if postgis installed
[postgres]$ pg_dumpall -h /tmp -f /tmp/old_backup.sql
[postgres]$ /opt/pgsql-13/bin/pg_ctl -D /var/lib/postgres/olddata/ stop
sudo systemctl start postgresql # in a new terminal window
[postgres]$ psql -f /tmp/old_backup.sql postgres
sudo rm /tmp/old_backup.sql
paru -Rns postgresql-12-upgrade
```

## development

```sh
systemctl start postgresql
cargo run
npm --prefix frontend install
npm --prefix frontend run dev # http://localhost:3000
# rustup override add nightly
# rustup override unset
```

### Debugging

`RUST_BACKTRACE=1 CACHE_TTL=0 RUST_LOG="warn,ruspk=trace,actix_web=info,actix_server=info" cargo run`

## lint

```sh
# formatting
# $ rustup component add rustfmt
cargo fmt
# fix common mmistakes
# $ rustup component add clippy
cargo clippy
# check security advisories
# $ cargo install cargo-audit
cargo audit
# Get latest versions defined in Cargo.toml
# $ cargo install cargo-update
cargo update
# update Cargo.toml
# $ cargo install cargo-edit
cargo upgrade
# check of errors
cargo check
# show errors in your favourite editor
# https://rust-analyzer.github.io/manual.html#rust-analyzer-language-server-binary
# $ rustup +nightly component add rust-analyzer-preview
```

## release

```sh
cargo build --release
RUST_LOG="warn" target/release/ruspk
npm --prefix frontend ci && npm --prefix frontend run build
cargo publish
```

Optimised build (**not** used for benchmarks and no measurable improvement):

`RUSTFLAGS="-C opt-level=3 -C debuginfo=0 -C target-cpu=native" cargo build --release`

<https://github.com/image-rs/image>

<https://tlakomy.com/the-truth-about-cookies-tokens-and-apis>




## Create a Key

```sh
cargo install sq
sq key generate --userid "synocommunity.com" --export pgpkey.pem
# or
gpg --generate-key
```

## Reset Database

```sh
psql -U postgres -d ruspk -f server/db/reset.sql && psql -U ruspk -d ruspk -f server/db/synorepo.sql
```

## Analyse Postgres Database

This is so the query planner has more information so it can make better choices.

```sh
vacuumdb -v -U postgres -Z ruspk
```

## Docker

```sh
podman pull docker.io/rust docker.io/postgres
podman build -t ruspk .
podman run --name postgres -e POSTGRES_PASSWORD=ruspk --shm-size=256MB -d ruspk
podman run --name ruspk -p 8080:8080 -e DATABASE_URL=postgresql://ruspk:ruspk@postgres/ruspk ruspk
```

### Docker Compose
```sh
podman-compose down
#podman volume rm ruspk_db-data
podman-compose up -d
podman cp server/db/synorepo.sql ruspk_db:/synorepo.sql
podman-compose exec db psql -U ruspk -d ruspk -f /synorepo.sql
podman-compose logs -f ruspk
```
