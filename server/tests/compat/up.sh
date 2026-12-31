#!/bin/bash
# Start throwaway containers: PostgreSQL with a copy of a spkrepo database,
# spkrepo itself and an S3 server, plus ruspk on the same data.
#   up.sh DUMP    pg_dump of a spkrepo database (any revision), -Fc or plain
#   up.sh down    remove everything again
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
dir=${COMPAT_DIR:-/tmp/ruspk-compat}
bin=${RUSPK_BIN:-$repo/target/release/ruspk}
image=ghcr.io/synocommunity/spkrepo:${SPKREPO_VERSION:-v0.9.7}
name=ruspk-compat

if [ "${1:-}" = down ]; then
    [ -f "$dir/run/ruspk.pid" ] && pkill -F "$dir/run/ruspk.pid" || true
    docker rm -f $name-pg $name-spkrepo $name-s3 >/dev/null 2>&1 || true
    docker network rm $name >/dev/null 2>&1 || true
    exit
fi
dump=$(realpath "${1:?usage: up.sh DUMP | down}")
"$0" down
mkdir -p "$dir"/{cfg,run/data,run/s3} && mkdir -p -m 700 "$dir/gpg"
printf 'SECRET_KEY="x"\nCACHE_TYPE="flask_caching.backends.NullCache"\nRATELIMIT_ENABLED=False\n' > "$dir/cfg/conf.py"
[ -f "$dir/testkey.pem" ] || {
    gpg -q --homedir "$dir/gpg" --batch --passphrase '' --quick-gen-key test@example.invalid rsa3072 sign never
    gpg -q --homedir "$dir/gpg" --batch --armor --export-secret-keys > "$dir/testkey.pem"
}
docker network create $name >/dev/null
docker run -d --rm --name $name-pg --network $name -p 127.0.0.1:55432:5432 \
    -e POSTGRES_USER=ruspk -e POSTGRES_PASSWORD=ruspk -e POSTGRES_DB=spkrepo "postgres:${POSTGRES_VERSION:-18}" >/dev/null
docker run -d --rm --name $name-s3 --user "$(id -u):$(id -g)" -p 127.0.0.1:55900:7070 -v "$dir/run/s3:/data" \
    -e ROOT_ACCESS_KEY=minio -e ROOT_SECRET_KEY=minio12345 versity/versitygw --iam-dir /tmp posix --nometa /data >/dev/null
psql() { docker exec -i $name-pg psql -U ruspk -d spkrepo -q -v ON_ERROR_STOP=1 "$@"; }
for _ in $(seq 60); do docker exec $name-pg pg_isready -h 127.0.0.1 -U ruspk >/dev/null && break; sleep .5; done
if [ "$(head -c 5 "$dump")" = PGDMP ]; then
    docker exec -i $name-pg pg_restore --no-owner -U ruspk -d spkrepo < "$dump"
else
    # plain SQL, without the roles and settings of the original server
    grep -avE '^(ALTER .* OWNER TO |ALTER DEFAULT PRIVILEGES |(CREATE|ALTER) (DATABASE|ROLE) |GRANT |REVOKE |\\(un)?restrict )' "$dump" | psql > /dev/null
fi
DATABASE_URL=postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo "$bin" migrate
run=(--network $name -v "$dir/cfg:/cfg:ro" -e SPKREPO_CONFIG=/cfg/conf.py
     -e SPKREPO_SQLALCHEMY_DATABASE_URI=postgresql+psycopg2://ruspk:ruspk@$name-pg/spkrepo)
docker run --rm "${run[@]}" "$image" flask db upgrade
psql -c 'refresh materialized view package_download_counts' -c 'vacuum analyze'
psql -Atc "select json_build_object('arch',(select json_agg(code) from architecture),'lang',(select json_agg(code) from language))" > "$dir/codes.json"
docker run -d --rm --name $name-spkrepo "${run[@]}" -p 127.0.0.1:55001:8000 "$image" >/dev/null
cd "$dir/run"
DATABASE_URL=postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo PGP_KEY_PATH=none STORAGE_PATH=$dir/run/data \
    URL=http://127.0.0.1:55001/nas CACHE_TTL=0 PORT=55002 RUST_LOG=ruspk=warn nohup "$bin" > ruspk.log 2>&1 &
echo $! > ruspk.pid
for _ in $(seq 60); do curl -so /dev/null http://127.0.0.1:55001/ && curl -so /dev/null http://127.0.0.1:55002/nas && break; sleep .5; done
echo "ready: spkrepo on :55001, ruspk on :55002"
