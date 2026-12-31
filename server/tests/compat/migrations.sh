#!/bin/bash
# Compare `ruspk migrate` with spkrepo's own migrations, on throwaway databases.
#   migrations.sh [DUMP...]
# Upgrades server/db/ruspk.sql with spkrepo and keeps a copy at every revision.
# `ruspk migrate` has to turn each copy into the schema of a new spkrepo database
# with the data that spkrepo's upgrade gives.
# DUMP: more databases to check (pg_dump -Fc); only their schema is compared.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
bin=${RUSPK_BIN:-$repo/target/release/ruspk}
image=ghcr.io/synocommunity/spkrepo:${SPKREPO_VERSION:-v0.9.7}
name=ruspk-migrations
work=$(mktemp -d)
trap 'docker rm -f $name-pg >/dev/null 2>&1 || true; docker network rm $name >/dev/null 2>&1 || true; rm -rf "$work"' EXIT

docker network create $name >/dev/null
docker run -d --rm --name $name-pg --network $name -p 127.0.0.1:55433:5432 \
    -e POSTGRES_USER=ruspk -e POSTGRES_PASSWORD=ruspk "postgres:${POSTGRES_VERSION:-18}" -c fsync=off >/dev/null
for _ in $(seq 60); do docker exec $name-pg pg_isready -h 127.0.0.1 -U ruspk >/dev/null && break; sleep .5; done
sql() { docker exec -i $name-pg psql -X -U ruspk -q -v ON_ERROR_STOP=1 -d "$@"; }
sql ruspk -c 'create role postgres superuser'
printf 'SECRET_KEY="x"\n' > "$work/conf.py"
chmod 755 "$work"
flask() { # DATABASE COMMAND: run with spkrepo's environment
    docker run --rm --network $name -v "$work:/cfg:ro" -e SPKREPO_CONFIG=/cfg/conf.py \
        -e SPKREPO_SQLALCHEMY_DATABASE_URI=postgresql+psycopg2://ruspk:ruspk@$name-pg/"$1" "$image" sh -c "$2"
}
migrate() { DATABASE_URL=postgresql://ruspk:ruspk@127.0.0.1:55433/$1 "$bin" migrate; }
schema() { docker exec $name-pg pg_dump -U ruspk -O -x --schema-only "$1" | grep -v '^\\\|^--\|^$'; }
# order of the rows, generated manifest ids and random user ids are not significant
data() {
    docker exec $name-pg pg_dump -U ruspk -O -x --data-only --inserts "$1" | grep '^INSERT\|setval' |
        sed -E "s/(INTO public.buildmanifest VALUES \()[0-9]+/\1ID/; /INTO public.\"user\"/s/'[0-9a-f]{32}'/RANDOM/" | sort
}

revisions=$(flask ruspk 'grep -hE "^(down_)?revision" migrations/versions/*.py' | python3 -c '
import re, sys
s = sys.stdin.read()
pairs = re.findall(r"^revision[^=]*= *\"(\w+)\"\ndown_revision[^=]*= *(?:\"(\w+)\"|None)", s, re.M)
following = {down: rev for rev, down in pairs}
rev = ""
while rev in following:
    rev = following[rev]
    print(rev)')
for db in spkrepo empty fresh legacy; do sql ruspk -c "create database $db"; done
sql spkrepo < "$repo/server/db/ruspk.sql" >/dev/null
flask fresh 'flask db upgrade' >/dev/null 2>&1 &
started=
for rev in $revisions; do
    if [ -z "$started" ]; then
        [ "$rev" = "$(sql spkrepo -Atc 'select version_num from alembic_version')" ] || continue
        started=1
    else
        flask spkrepo "flask db upgrade $rev" >/dev/null 2>&1
    fi
    # duplicates that a31d062ef2ac has to merge
    [ "$rev" != 3f5664905242 ] || sql spkrepo -c "insert into download_stat (package_id, date, count)
        select id, '2026-01-01', n from (select id from package order by id limit 3) p, generate_series(1, 3) n"
    sql ruspk -c "create database r$rev template spkrepo"
    case $rev in 3f5664905242) stats=1 ;; esac
    if [ -n "${stats:-}" ]; then late="${late:-} r$rev"; else early="${early:-} r$rev"; fi
done
wait
i=0
for dump in "$@"; do
    i=$((i + 1))
    sql ruspk -c "create database dump$i"
    docker exec -i $name-pg pg_restore --no-owner -U ruspk -d dump$i < "$dump"
done
# the first schema of ruspk, unused
git -C "$repo" show d12b878:migrations/postgres/2020-05-16-052922_create_tables/up.sql | sql legacy

# the one column that spkrepo does not have
for db in fresh spkrepo; do sql $db -c 'alter table "user" add column ruspk_two_factor text'; done
schema fresh > "$work/schema"; data fresh > "$work/fresh.data"; data spkrepo > "$work/spkrepo.data"
# copies from before the statistics were inserted
sed "/INTO public.download_stat /d; s/\(download_stat_id_seq', \)[0-9]*, true/\11, false/" "$work/spkrepo.data" > "$work/early.data"
check() { # DATABASE EXPECTED_DATA
    migrate "$1" > "$work/$1.log" 2>&1 && migrate "$1" >> "$work/$1.log" 2>&1 || { echo "FAIL $1"; cat "$work/$1.log"; return 1; }
    schema "$1" > "$work/$1.schema"
    diff "$work/schema" "$work/$1.schema" > "$work/$1.diff" || { echo "FAIL $1: schema"; head -40 "$work/$1.diff"; return 1; }
    [ -z "$2" ] || data "$1" | diff "$2" - > "$work/$1.diff" || { echo "FAIL $1: data"; head -20 "$work/$1.diff"; return 1; }
    # spkrepo must consider it up to date as well
    [ "$(sql "$1" -Atc 'select version_num from alembic_version')" = "$(sql fresh -Atc 'select version_num from alembic_version')" ] || { echo "FAIL $1: revision"; return 1; }
    echo "ok   $1"
}
failed=0; running=
run() { check "$@" & running="$running $!"; [ "$(jobs -rp | wc -l)" -lt 6 ] || wait -n || true; }
for db in ${early:-}; do run "$db" "$work/early.data"; done
for db in ${late:-}; do run "$db" "$work/spkrepo.data"; done
for db in empty legacy; do run $db "$work/fresh.data"; done
for n in $(seq $i); do run dump$n ""; done
for pid in $running; do wait "$pid" || failed=1; done
exit $failed
