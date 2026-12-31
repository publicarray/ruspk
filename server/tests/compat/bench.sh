#!/bin/bash
# Requests per second of the package list for ruspk and spkrepo on the same
# database, one at a time. Needs wrk, and up.sh to have been run.
#   bench.sh [SECONDS]    for each measurement, default 10
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=${COMPAT_DIR:-/tmp/ruspk-compat}
bin=${RUSPK_BIN:-$here/../../../target/release/ruspk}
image=ghcr.io/synocommunity/spkrepo:${SPKREPO_VERSION:-v0.9.7}
seconds=${1:-10}
query='nas?package_update_channel=stable&build=72806&language=enu&major=7&micro=1&arch=geminilake&minor=2'
db=ruspk:ruspk@127.0.0.1:55432/spkrepo
name=ruspk-compat-bench
pid=
stop() {
    if [ -n "$pid" ]; then kill "$pid" && wait "$pid" 2>/dev/null || true; pid=; fi
    docker rm -f $name >/dev/null 2>&1 || true
}
trap 'stop; docker rm -f $name-redis >/dev/null 2>&1 || true' EXIT
docker rm -f $name-redis >/dev/null 2>&1 || true
docker run -d --rm --name $name-redis -p 127.0.0.1:55379:6379 redis >/dev/null
mkdir -p "$dir/bench"
common='SECRET_KEY="x"\nRATELIMIT_ENABLED=False\n'
printf "$common"'CACHE_TYPE="flask_caching.backends.NullCache"\n' > "$dir/bench/none.py"
printf "$common"'CACHE_REDIS_URL="redis://127.0.0.1:55379/0"\n' > "$dir/bench/redis.py"

ruspk() { # TTL
    DATABASE_URL=postgresql://$db PGP_KEY_PATH=none STORAGE_PATH=$dir/run/data CACHE_TTL=$1 PORT=55040 RUST_LOG=error "$bin" & pid=$!
}
spkrepo() { # CONFIG
    docker run -d --rm --name $name --network host -v "$dir/bench:/cfg:ro" -e SPKREPO_CONFIG=/cfg/$1.py \
        -e SPKREPO_SQLALCHEMY_DATABASE_URI=postgresql+psycopg2://$db "$image" gunicorn -b 127.0.0.1:55040 -w "$(nproc)" wsgi:app >/dev/null
}
load() { wrk --latency --timeout 60s -H 'Connection: Close' -c "$1" -t "$2" -d "${seconds}s" "http://127.0.0.1:55040/$query"; }
measure() { # LABEL
    for _ in $(seq 100); do curl -sfo /dev/null "http://127.0.0.1:55040/$query" && break; sleep .2; done
    curl -sf "http://127.0.0.1:55040/$query" > "$dir/bench/body"
    load 32 8 > /dev/null # warm up all workers
    for load in "100 8" "1 1"; do
        out=$(load $load)
        printf '%-22s %4s clients  %9s requests/s   50%% %9s   99%% %9s   %s packages %s\n' "$1" "${load% *}" \
            "$(awk '/Requests\/sec/ {print $2}' <<<"$out")" "$(awk '$1 == "50%" {print $2}' <<<"$out")" "$(awk '$1 == "99%" {print $2}' <<<"$out")" \
            "$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(len(d["packages"] if isinstance(d, dict) else d))' "$dir/bench/body")" \
            "$(grep -E 'Non-2xx|Socket errors' <<<"$out" | xargs || true)"
    done
    if [ -n "$pid" ]; then echo "    memory: $(awk '/VmRSS/ {printf "%.0f MB", $2 / 1024}' /proc/"$pid"/status)"
    else echo "    memory: $(docker stats --no-stream --format '{{.MemUsage}}' $name)"; fi
    stop
}
ruspk 0; measure "ruspk, no cache"
spkrepo none; measure "spkrepo, no cache"
ruspk 1800; measure "ruspk, memory cache"
spkrepo redis; measure "spkrepo, Redis cache"
