"""Responses from the cache are the same as without it, compressed or not. See README.md."""
import gzip, itertools, json, os, subprocess, sys, time, urllib.error, urllib.request
from concurrent.futures import ThreadPoolExecutor

DIR = os.environ.get("COMPAT_DIR", "/tmp/ruspk-compat")
BIN = os.environ.get("RUSPK_BIN", os.path.abspath(__file__ + "/../../../../target/release/ruspk"))
PLAIN, CACHED = "http://127.0.0.1:55002", "http://127.0.0.1:55041"  # up.sh starts the first one with CACHE_TTL=0


def fetch(url, **headers):
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60) as r:
            body = r.read()
            compressed = r.headers["Content-Encoding"] == "gzip"
            if compressed and "accept-encoding" not in (r.headers["Vary"] or "").lower():
                return "no Vary header"
            return compressed, r.headers["Content-Type"], gzip.decompress(body) if compressed else body
    except urllib.error.HTTPError as e:
        return e.code


def same(path):
    expected = fetch(PLAIN + path)
    accept = {"Accept-Encoding": "gzip"}
    # the first one fills the cache, the others read from it
    found = [fetch(CACHED + path, **accept), fetch(CACHED + path, **accept), fetch(CACHED + path)]
    if isinstance(expected, int):
        return found == [expected] * 3
    return found == [(True, *expected[1:])] * 2 + [expected]


# a small cache, so that entries are also dropped
env = dict(os.environ, DATABASE_URL="postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo", PORT="55041", PGP_KEY_PATH="none",
           STORAGE_PATH=DIR + "/run/data", URL="http://127.0.0.1:55001/nas", RUST_LOG="error", CACHE_SIZE_MB="1")
server = subprocess.Popen([BIN], env=env, cwd=DIR + "/run")
try:
    for _ in range(50):
        try:
            urllib.request.urlopen(CACHED + "/api/settings")
            break
        except OSError:
            time.sleep(0.1)
    archs = json.load(open(DIR + "/codes.json"))["arch"] + ["nope"]
    paths = [f"/nas?arch={arch}&build={build}&language={language}&major={build // 10000}"
             for arch, (build, language) in itertools.product(archs, ((90080, "enu"), (72806, "ger"), (25556, "xxx"), (15047, "fre")))]
    paths += ["/api/package?size=100", "/api/package?arch=geminilake&page=2", "/api/package?arch=nope", "/api/package?q=git"]
    with ThreadPoolExecutor(8) as pool:
        bad = [path for path, ok in zip(paths, pool.map(same, paths)) if not ok]
finally:
    server.terminate()
    server.wait()
print(f"{len(paths)} responses compared, {len(bad)} differ", bad[:3])
sys.exit(bool(bad))
