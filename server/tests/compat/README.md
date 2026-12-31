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
server/tests/compat/up.sh down
```

`accounts.py` can run at the same time as the others, but `e2e.py` changes packages
that `parity.py` and `pages.py` compare. `accounts.py` uses its own mail and Turnstile servers.

`migrations.sh [DUMP...]` runs on its own and compares `ruspk migrate` with
spkrepo's migrations, starting from every revision.

Your own database is only read by `pg_dump`. Set `SPKREPO_VERSION` to compare
with another release, `POSTGRES_VERSION` (default 18) for another PostgreSQL and
`RUSPK_BIN` to test another binary.
