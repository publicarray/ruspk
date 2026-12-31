"""Two-factor login: setup, codes, recovery, required roles. See README.md."""
import base64, hashlib, hmac, json, os, struct, subprocess, sys, time, urllib.error, urllib.request
from concurrent.futures import ThreadPoolExecutor

DIR = os.environ.get("COMPAT_DIR", "/tmp/ruspk-compat")
REPO = os.path.abspath(__file__ + "/../../../..")
BIN = os.environ.get("RUSPK_BIN", REPO + "/target/release/ruspk")
HASH = open(REPO + "/server/tests/flask_hashes.txt").readline().strip()  # "s3cret"
OPTIONAL, REQUIRED, KEYLESS, ROTATED = (f"http://127.0.0.1:{port}" for port in range(55044, 55048))
failed = client = 0


def check(name, ok, info=""):
    global failed
    failed += not ok
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else f"  {info!r}"[:600]))


def sql(query):
    command = ["docker", "exec", "-i", "ruspk-compat-pg", "psql", "-U", "ruspk", "-d", "spkrepo", "-qAt", "-v", "ON_ERROR_STOP=1"]
    r = subprocess.run(command, input=query, capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(r.stderr)
    return r.stdout.strip()


def call(method, path, body=None, token=None, host=OPTIONAL):
    global client
    client += 1  # another address each time, so that only the limit per account applies
    headers = {"Content-Type": "application/json", "X-Real-IP": f"10.1.{client // 250}.{client % 250}"}
    if token:
        headers["Authorization"] = "Bearer " + token
    data = None if body is None else json.dumps(body).encode()
    try:
        with urllib.request.urlopen(urllib.request.Request(host + path, data, headers, method=method), timeout=30) as r:
            return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()


def totp(secret, shift=0):
    digest = hmac.digest(base64.b32decode(secret), struct.pack(">q", int(time.time()) // 30 + shift), "sha1")
    return f"{(struct.unpack_from('>I', digest, digest[-1] & 15)[0] & 0x7FFFFFFF) % 1000000:06}"


login = lambda name, code=None, host=OPTIONAL: call("POST", "/login", {"username": name, "password": "s3cret", "code": code}, host=host)
state = lambda name: sql(f"""select ruspk_two_factor from "user" where username='{name}'""")
# forget which code was the last one, instead of waiting 30 seconds for the next
rewind = lambda name: sql(f"""update "user" set ruspk_two_factor = (ruspk_two_factor::jsonb || '{{"used":0}}')::text where username='{name}'""")
cleanup = lambda: sql("""delete from user_role where user_id in (select id from "user" where username like 'tf\\_%'); delete from "user" where username like 'tf\\_%'""")
uid = lambda name: int(sql(f"""select id from "user" where username='{name}'"""))


def enable(name, token, host=OPTIONAL):
    secret = call("POST", "/api/profile/two_factor/setup", {}, token, host)[1]["secret"]
    return secret, *call("POST", "/api/profile/two_factor", {"password": "s3cret", "secret": secret, "code": totp(secret)}, token, host)


log = open(DIR + "/run/two_factor.log", "w")


def environment(port, **settings):
    env = dict(os.environ, DATABASE_URL="postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo", PORT=str(port), STORAGE_PATH=DIR + "/run/data",
               PGP_KEY_PATH="none", RUST_LOG="error", PASSWORD_SALT="password-salt", JWT_SECRET="test", CLIENT_IP_HEADER="X-Real-IP")
    env.pop("TWO_FACTOR_REQUIRED", None)
    return {**env, **settings}


run = lambda env, *args: subprocess.run([BIN, *args], env=env, cwd=DIR + "/run", capture_output=True, text=True, timeout=20)
cleanup()
for name, roles in (("tf_admin", "'admin'"), ("tf_boss", "'admin'"), ("tf_dev", "'developer'"), ("tf_user", "''"), ("tf_race", "''")):
    sql(f"""with n as (insert into "user"(username,email,password,active,confirmed_at,fs_uniquifier)
              values('{name}','{name}@example.com','{HASH}',true,now(),'{name}') returning id)
            insert into user_role select n.id,r.id from n,role r where r.name in ({roles})""")
servers = [subprocess.Popen([BIN], env=environment(port, **settings), cwd=DIR + "/run", stderr=log) for port, settings in
           ((55044, {}), (55045, {"TWO_FACTOR_REQUIRED": "admin"}), (55046, {"JWT_SECRET": ""}), (55047, {"JWT_SECRET": "other"}))]
try:
    for host in (OPTIONAL, REQUIRED, KEYLESS, ROTATED):
        for _ in range(50):
            try:
                urllib.request.urlopen(host + "/api/settings")
                break
            except OSError:
                time.sleep(0.1)

    # setup
    token = login("tf_dev")[1]
    s, setup = call("POST", "/api/profile/two_factor/setup", {}, token)
    secret = setup["secret"]
    check("setup", s == 200 and secret in setup["uri"] and setup["qr"].startswith("<svg") and len(base64.b32decode(secret)) == 20, setup)
    check("setup changes nothing", state("tf_dev") == "" and login("tf_dev")[0] == 200)
    turn_on = lambda **c: call("POST", "/api/profile/two_factor", {"password": "s3cret", "secret": secret, "code": totp(secret, -1), **c}, token)
    check("needs login, password, code, good secret", [call("POST", "/api/profile/two_factor/setup", {})[0], turn_on(password="wrong")[0], turn_on(code="123")[0], turn_on(secret="AAAA")[0], turn_on(secret="?")[0]] == [401, 422, 422, 422, 422])
    s, on = turn_on()
    check("turn on", s == 200 and len(set(on["recovery_codes"])) == 10, on)
    check("nothing readable in the database", secret not in state("tf_dev") and not any(c in state("tf_dev") for c in on["recovery_codes"]))
    check("old sessions end, the new one works", call("GET", "/api/profile", token=token)[0] == 401 and call("GET", "/api/profile", token=on["token"])[0] == 200)
    check("cannot be replaced", call("POST", "/api/profile/two_factor/setup", {}, on["token"])[0] == 409)
    profile = call("GET", "/api/profile", token=on["token"])[1]
    check("profile", profile["two_factor"] == {"enabled": True, "required": False, "available": True, "recovery_codes": 10} and secret not in json.dumps(profile), profile)

    # login
    check("password alone is not enough", login("tf_dev") == (401, "two_factor_required") == login("tf_dev", " "))
    check("wrong password says nothing about it", call("POST", "/login", {"username": "tf_dev", "password": "x", "code": "1"}) == (401, "invalid credentials"))
    rewind("tf_dev")
    code = totp(secret)
    s, token = login("tf_dev", code[:3] + " " + code[3:])
    check("login with code", s == 200 and call("GET", "/api/profile", token=token)[0] == 200, token)
    check("code works once", login("tf_dev", code) == (401, "two_factor_invalid"))
    check("recovery code works once", [login("tf_dev", c)[0] for c in (on["recovery_codes"][0].upper(), on["recovery_codes"][0], on["recovery_codes"][1])] == [200, 401, 200])
    check("one less each time", call("GET", "/api/profile", token=token)[1]["two_factor"]["recovery_codes"] == 8)
    s, new = call("POST", "/api/profile/two_factor/recovery_codes", {"code": on["recovery_codes"][2]}, token)
    check("new recovery codes replace the old ones", s == 200 and [login("tf_dev", c)[0] for c in (on["recovery_codes"][3], new["recovery_codes"][3])] == [401, 200], new)
    rewind("tf_dev")
    check("other JWT_SECRET: only recovery codes", [login("tf_dev", c, ROTATED)[0] for c in (totp(secret), new["recovery_codes"][4])] == [401, 200])

    # the same code at the same time
    _, s, race = enable("tf_race", login("tf_race")[1])
    with ThreadPoolExecutor(8) as pool:
        results = sorted(r[0] for r in pool.map(lambda _: login("tf_race", race["recovery_codes"][0]), range(8)))
    check("parallel use of one code", results == [200] + [401] * 7, results)
    results = [login("tf_race", "000000")[0] for _ in range(12)]
    check("limit per account", results[-1] == 429 and login("tf_race", race["recovery_codes"][1])[0] == 429, results)
    check("others are not affected", login("tf_dev", new["recovery_codes"][5])[0] == 200)

    # turn off
    off = lambda code, token: call("POST", "/api/profile/two_factor/disable", {"code": code}, token)
    check("turning off needs a code, the session stays", off("000000", token)[0] == 422 and call("GET", "/api/profile", token=token)[0] == 200)
    check("turn off", off(new["recovery_codes"][6], token)[0] == 200 and login("tf_dev")[0] == 200 and state("tf_dev") == "" and off("1", token)[0] == 409)

    # administrators
    admin = login("tf_admin")[1]
    enable("tf_dev", login("tf_dev")[1])
    action = lambda name, token: call("POST", "/api/user/action/disable_two_factor", {"ids": [uid(name)]}, token)
    listed = lambda: call("GET", "/api/user?q=tf_dev", token=admin)[1][0]["two_factor"]
    check("user list", listed() is True)
    check("others cannot turn it off", action("tf_dev", login("tf_user")[1])[0] == 403)
    check("administrator turns it off", action("tf_dev", admin) == (200, 1) and listed() is False and login("tf_dev")[0] == 200)
    _, s, on = enable("tf_admin", admin)
    check("but not for themselves", action("tf_admin", on["token"])[0] == 409 and state("tf_admin") != "")
    r = run(environment(1), "disable-2fa", "-u", "tf_admin")
    check("command line", r.returncode == 0 and state("tf_admin") == "" and run(environment(1), "disable-2fa", "-u", "tf_nobody").returncode == 1, r)

    # required
    s, boss = login("tf_boss", host=REQUIRED)
    closed = [("GET", "/api/user", None), ("GET", "/api/admin/dashboard", None), ("POST", "/api/profile/api_key", {}), ("DELETE", f"/api/user/{uid('tf_user')}", None), ("GET", "/api//user", None), ("GET", "/api/%75ser", None)]
    results = [call(m, p, b, boss, REQUIRED)[0] for m, p, b in closed]
    check("required: nothing but the profile", s == 200 and set(results) <= {403, 404} and results[:4] == [403] * 4 and call("GET", "/api/profile", token=boss, host=REQUIRED)[1]["two_factor"]["required"], results)
    _, s, on = enable("tf_boss", boss, REQUIRED)
    check("required: everything after setup", s == 200 and call("GET", "/api/user", token=on["token"], host=REQUIRED)[0] == 200)
    check("required: not for other roles", call("GET", "/api/admin/dashboard", token=login("tf_dev", host=REQUIRED)[1], host=REQUIRED)[0] == 200)

    # settings
    s, plain = login("tf_user", host=KEYLESS)
    check("not offered without JWT_SECRET", call("POST", "/api/profile/two_factor/setup", {}, plain, KEYLESS)[0] == 503 and not call("GET", "/api/profile", token=plain, host=KEYLESS)[1]["two_factor"]["available"])
    check("wrong settings stop the start", [run(environment(55048, **e)).returncode for e in ({"TWO_FACTOR_REQUIRED": "admins"}, {"TWO_FACTOR_REQUIRED": "all", "JWT_SECRET": ""})] == [2, 2])

    # spkrepo has to work with the additional column
    code = "from wsgi import app\nfrom spkrepo.models import User\nfrom spkrepo.ext import db\nwith app.app_context():\n u=db.session.query(User).filter_by(username='tf_boss').one(); u.github_access_token='x'; db.session.commit(); print(u.email)"
    r = subprocess.run(["docker", "exec", "-i", "ruspk-compat-spkrepo", "python", "-c", code], capture_output=True, text=True)
    check("spkrepo changes the user and keeps it", "tf_boss@example.com" in r.stdout and state("tf_boss") != "", r.stderr[-400:])
finally:
    for server in servers:
        server.terminate()
        server.wait()
    cleanup()
check("no panics", "panicked" not in open(DIR + "/run/two_factor.log").read())
print("FAILED" if failed else "ALL PASSED")
sys.exit(failed > 0)
