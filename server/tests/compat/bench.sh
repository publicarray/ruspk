#!/bin/bash
# Requests per second of the package list for ruspk and spkrepo on the same
# database, one at a time. Needs wrk, and up.sh to have been run.
#   bench.sh [SECONDS]        one list, for each measurement, default 10
#   bench.sh mix [SECONDS]    devices as in the download statistics, starting
#                             with an empty cache, in three periods, default 10
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=${COMPAT_DIR:-/tmp/ruspk-compat}
bin=${RUSPK_BIN:-$here/../../../target/release/ruspk}
image=ghcr.io/synocommunity/spkrepo:${SPKREPO_VERSION:-v0.9.7}
mode=one
if [ "${1:-}" = mix ]; then mode=mix; shift; fi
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
    usage
    stop
}
usage() {
    if [ -n "$pid" ]; then echo "    memory: $(awk '/VmRSS/ {printf "%.0f MB", $2 / 1024}' /proc/"$pid"/status)"
    else echo "    memory: $(docker stats --no-stream --format '{{.Name}} {{.MemUsage}}' $name $name-redis | xargs)"; fi
}
mix() { # LABEL [ACCEPT-ENCODING]
    for _ in $(seq 100); do curl -so /dev/null "http://127.0.0.1:55040/nas" && break; sleep .2; done
    for period in 0 1 2; do
        out=$(wrk --latency --timeout 60s -H 'Connection: Close' -H "Accept-Encoding: ${2:-identity}" -c 100 -t 8 -d "${seconds}s" -s "$dir/bench/mix.lua" http://127.0.0.1:55040 -- "$dir/bench/urls" $period)
        printf '%-22s period %s  %9s requests/s   50%% %9s   99%% %9s   %s\n' "$1" $((period + 1)) "$(awk '/Requests\/sec/ {print $2}' <<<"$out")" \
            "$(awk '$1 == "50%" {print $2}' <<<"$out")" "$(awk '$1 == "99%" {print $2}' <<<"$out")" "$(grep -E 'Non-2xx|Socket errors' <<<"$out" | xargs || true)"
    done
    usage
    stop
}
if [ $mode = mix ]; then
    # real frequency of devices; the languages are not in the statistics and assumed
    docker exec ruspk-compat-pg psql -U ruspk -d spkrepo -Atc "select a.code, f.version, f.build, sum(s.count) from download_stat s
        join architecture a on a.id = s.architecture_id join firmware f on f.build = s.firmware_build
        where s.date >= current_date - 90 and f.type = 'dsm' group by 1, 2, 3 order by 1, 3" | python3 -c '
import random, sys
random.seed(1)
rows = [line.strip().split("|") for line in sys.stdin]
others = "cht chs krn ita spn jpn dan nor sve nld rus plk ptb ptg hun trk csy".split()
languages = ["enu", "ger", "fre", *others]
names = {"88f628x": "88f6281"}  # as devices call themselves
devices = random.choices(rows, [int(row[3]) for row in rows], k=400000)
spoken = random.choices(languages, [50, 10, 10, *[30 / len(others)] * len(others)], k=400000)
urls = [f"/nas?package_update_channel=stable&build={build}&language={language}&major={version[0]}&minor={version[2:]}&arch={names.get(arch, arch)}"
        for (arch, version, build, _), language in zip(devices, spoken)]
print("\n".join(urls))
print(f"{len(rows)} devices, {len(set(urls))} different lists in {len(urls)} requests", file=sys.stderr)' > "$dir/bench/urls"
    cat > "$dir/bench/mix.lua" <<'LUA'
-- each thread and period starts at another place in the same list of requests
local threads = 0
function setup(thread) thread:set("id", threads); threads = threads + 1 end
function init(args)
    urls = {}
    for line in io.lines(args[1]) do urls[#urls + 1] = line end
    position = math.floor(#urls * (id + tonumber(args[2]) / 3) / 8)
end
function request()
    position = position % #urls + 1
    return wrk.format("GET", urls[position])
end
LUA
    ruspk 1800; mix "ruspk, memory cache"
    ruspk 1800; mix "ruspk, gzip clients" gzip
    spkrepo redis; mix "spkrepo, Redis cache"
    exit
fi
ruspk 0; measure "ruspk, no cache"
spkrepo none; measure "spkrepo, no cache"
ruspk 1800; measure "ruspk, memory cache"
spkrepo redis; measure "spkrepo, Redis cache"
