"""Cache and security headers are those of spkrepo, and nothing private may be kept by a CDN. See README.md."""
import json, os, re, subprocess, sys, time, urllib.error, urllib.request

DIR = os.environ.get("COMPAT_DIR", "/tmp/ruspk-compat")
BIN = os.environ.get("RUSPK_BIN", os.path.abspath(__file__ + "/../../../../target/release/ruspk"))
RUSPK, SPKREPO, UI = "http://127.0.0.1:55002", "http://127.0.0.1:55001", "http://127.0.0.1:55042"
REPO = os.path.abspath(__file__ + "/../../../..")
SAME = ["X-Content-Type-Options", "X-Frame-Options", "Referrer-Policy", "Permissions-Policy", "Strict-Transport-Security"]
failed = 0


def check(name, ok, info=""):
    global failed
    failed += not ok
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else f"  {info!r}"[:600]))


def fetch(url, method="GET", data=None, **headers):
    request = urllib.request.Request(url, data, {k.replace("_", "-"): v for k, v in headers.items()}, method=method)
    try:
        with urllib.request.urlopen(request, timeout=60) as r:
            return r.status, r.headers
    except urllib.error.HTTPError as e:
        return e.code, e.headers


query = "arch=geminilake&build=72806&language=enu&major=7&minor=2"
form = {"Content_Type": "application/x-www-form-urlencoded"}
for name, method, path, data in [
    ("package list", "GET", "/nas?" + query, None), ("package list with POST", "POST", "/nas", query.encode()),
    ("wrong request", "GET", "/nas?arch=x", None), ("missing file", "GET", "/nas/none/1/none.spk", None),
]:
    ours, theirs = (fetch(host + path, method, data, **(form if data else {})) for host in (RUSPK, SPKREPO))
    check(name, ours[0] == theirs[0] and all(ours[1][h] == theirs[1][h] for h in ["Cache-Control", *SAME]),
          (ours[0], ours[1].items(), theirs[0], theirs[1].items()))

# all routes of the API that are in the code, so that new ones are tested too
PUBLIC = {"/api/package", "/api/package/{name}", "/api/architectures"}
routes = set()
for file in os.listdir(REPO + "/server/src/api"):
    for path in re.findall(r'#\[get\("([^"]+)"', open(f"{REPO}/server/src/api/{file}").read()):
        routes.add(path if path.startswith("/api/") else "/api" + path)
check("found the routes", PUBLIC < routes and {"/api/profile", "/api/admin/{list}"} < routes, routes)
for route in sorted(routes):
    path = route.replace("{name}", "git").replace("{list}", "user").replace("{id}", "1")
    for auth in ({}, {"Authorization": "Bearer nope"}):
        status, headers = fetch(RUSPK + path, **auth)
        expected = "public" if route in PUBLIC else "no-store, private"
        check(f"{route} {'with' if auth else 'without'} token", headers["Cache-Control"] == expected, (status, headers.items()))
status, headers = fetch(RUSPK + "/login", "POST", json.dumps({"username": "x", "password": "x"}).encode(), Content_Type="application/json")
check("login", headers["Cache-Control"] == "no-store, private", (status, headers.items()))
check("data loads nothing", headers["Content-Security-Policy"].startswith("default-src 'none'; frame-ancestors"))

status, headers = fetch(RUSPK + "/nas?" + query, X_Forwarded_Proto="https")
check("HSTS behind a proxy with TLS", headers["Strict-Transport-Security"] == "max-age=31536000; includeSubDomains", headers.items())

# with the web UI, which needs `npm run build`
env = dict(os.environ, DATABASE_URL="postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo", PORT="55042", PGP_KEY_PATH="none",
           STORAGE_PATH=DIR + "/run/data", UI_PATH=REPO + "/frontend/dist", RUST_LOG="error")
server = subprocess.Popen([BIN], env=env, cwd=DIR + "/run")
try:
    for _ in range(50):
        try:
            urllib.request.urlopen(UI + "/api/settings")
            break
        except OSError:
            time.sleep(0.1)
    for path in ("/", "/packages", "/package/git", "/admin"):
        status, headers = fetch(UI + path)
        check(f"page {path}", status == 200 and headers["Cache-Control"] == "no-cache" and headers["X-Frame-Options"] == "SAMEORIGIN"
              and headers["Cross-Origin-Opener-Policy"] == "same-origin"
              and "script-src 'self'" in headers["Content-Security-Policy"], (status, headers.items()))
    page = urllib.request.urlopen(UI + "/").read().decode()
    check("no inline scripts or styles", not re.search(r"<script(?![^>]*src=)|<style|style=", page), page)
    asset = re.search(r'src="(/assets/[^"]+)"', page)[1]
    check("assets are kept", "immutable" in fetch(UI + asset)[1]["Cache-Control"])
    # what the health checks of Fastly ask for
    for method, path in (("HEAD", "/robots.txt"), ("GET", "/?package_update_channel=beta&build=24922&language=enu&major=6&micro=2&arch=x86&minor=2")):
        status, _ = fetch(UI + path, method)
        check(f"health check {method} {path[:12]}", status == 200, status)
finally:
    server.terminate()
    server.wait()

print("FAILED" if failed else "ALL PASSED")
sys.exit(bool(failed))
