# Compatibility tests

Run ruspk and spkrepo side by side on copies of the same database and compare
them. Needs Docker, Python 3, GnuPG and a dump of a spkrepo database:

```sh
cargo build --release
docker exec ruspk_db pg_dump -U ruspk -Fc ruspk > /tmp/ruspk.dump
server/tests/compat/up.sh /tmp/ruspk.dump
python3 server/tests/compat/parity.py /tmp/ruspk-compat/codes.json  # package lists
python3 server/tests/compat/pages.py                                # package pages of the web UI
python3 server/tests/compat/e2e.py                                  # publishing, admin, storage, statistics
python3 server/tests/compat/accounts.py                             # registration, passwords, users
python3 server/tests/compat/two_factor.py                           # two-factor login
python3 server/tests/compat/admin.py                                # admin lists, details, statistics, first account
python3 server/tests/compat/cache.py                                # cached and compressed responses
python3 server/tests/compat/headers.py                              # cache and security headers, needs a built UI
server/tests/compat/up.sh down
```

The others can run at the same time, but `e2e.py` changes packages
that `parity.py`, `pages.py` and `admin.py` compare. `accounts.py` uses its own mail and Turnstile servers.

`bench.sh [mix] [SECONDS]` measures requests per second of both, see `server/benchmark.md`.
It needs `wrk`, and nothing else should run at the same time.

`migrations.sh [DUMP...]` runs on its own and compares `ruspk migrate` with
spkrepo's migrations, starting from every revision.

Your own database is only read by `pg_dump`. Set `SPKREPO_VERSION` to compare
with another release, `POSTGRES_VERSION` (default 18) for another PostgreSQL and
`RUSPK_BIN` to test another binary.
