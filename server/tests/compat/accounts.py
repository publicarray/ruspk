"""Accounts: registration, passwords, users and maintainers. See README.md."""
import email, http.cookiejar, http.server, json, os, re, socketserver, subprocess, sys, threading, time
import urllib.error, urllib.parse, urllib.request

DIR = os.environ.get("COMPAT_DIR", "/tmp/ruspk-compat")
REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
BIN = os.environ.get("RUSPK_BIN", REPO + "/target/release/ruspk")
HASH = open(REPO + "/server/tests/flask_hashes.txt").readline().strip()  # "s3cret"
RUSPK, SPKREPO = "http://127.0.0.1:55020", "http://127.0.0.1:55001"
# spkrepo refuses addresses in reserved domains such as .invalid. All mail goes to the server below.
failed = 0
mails = []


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


class Smtp(socketserver.StreamRequestHandler):
    def handle(self):
        say = lambda line: self.wfile.write(line.encode() + b"\r\n")
        say("220 test")
        while line := self.rfile.readline():
            command = line[:4].upper()
            if command == b"DATA":
                say("354 go")
                data = b""
                while (line := self.rfile.readline()) != b".\r\n":
                    data += line.removeprefix(b".") if line.startswith(b"..") else line
                mails.append(email.message_from_bytes(data))
            say({b"QUIT": "221 bye", b"EHLO": "250 test"}.get(command, "250 ok"))
            if command == b"QUIT":
                return


class Turnstile(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        form = urllib.parse.parse_qs(self.rfile.read(int(self.headers["content-length"])).decode())
        ok = form.get("secret") == ["secret"] and form.get("response") == ["human"]
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps({"success": ok, "hostname": "example.com"}).encode())

    def log_message(self, *args):
        pass


client = 0


def call(method, path, body=None, token=None, ip=None):
    """Every call comes from another address unless `ip` is given."""
    global client
    client += 1
    headers = {"Content-Type": "application/json", "X-Real-IP": ip or f"10.0.{client // 250}.{client % 250}"}
    if token:
        headers["Authorization"] = "Bearer " + token
    data = None if body is None else json.dumps(body).encode()
    try:
        with urllib.request.urlopen(urllib.request.Request(RUSPK + path, data, headers, method=method), timeout=30) as r:
            return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()


def login(name, password="s3cret"):
    return call("POST", "/login", {"username": name, "password": password})


def mail_link(count, page):
    """The token in the newest of `count` mails"""
    for _ in range(50):
        if len(mails) >= count:
            break
        time.sleep(0.1)
    if len(mails) != count:
        return None
    text = mails[-1].get_payload(decode=True).decode()
    found = re.search(r"https://repo\.example/" + page + r"\?t=(\S+)", text)
    return found and found[1]


def spkrepo_login(address, password):
    opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    page = opener.open(SPKREPO + "/login").read().decode()
    csrf = re.search(r'name="csrf_token"[^>]*value="([^"]+)"', page)[1]
    form = urllib.parse.urlencode({"csrf_token": csrf, "email": address, "password": password}).encode()
    opener.open(SPKREPO + "/login", form)
    try:
        return "/profile" in opener.open(SPKREPO + "/profile").geturl().split("?")[0]
    except urllib.error.HTTPError:
        return False


def cleanup():
    sql("""delete from package_user_maintainer where package_id in (select id from package where name like 'yy-%')
             or user_id in (select id from "user" where username like 'yy%');
           delete from package where name like 'yy-%';
           delete from user_role where user_id in (select id from "user" where username like 'yy%');
           delete from "user" where username like 'yy%';""")


def start(port=55020, **settings):
    env = dict(os.environ, DATABASE_URL="postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo", PORT=str(port),
               STORAGE_PATH=DIR + "/run/accounts-data", PGP_KEY_PATH="none", RUST_LOG="error", PASSWORD_SALT="password-salt",
               JWT_SECRET="test", CLIENT_IP_HEADER="X-Real-IP", **settings)
    os.makedirs(env["STORAGE_PATH"], exist_ok=True)
    process = subprocess.Popen([BIN], env=env, cwd=DIR + "/run", stderr=log)
    for _ in range(50):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{port}/api/settings")
            break
        except OSError:
            time.sleep(0.1)
    return process


cleanup()
for name, roles, active, confirmed in (
    ("yy_admin", "'admin'", True, "now()"), ("yy_pkg", "'package_admin'", True, "now()"), ("yy_dev", "'developer'", True, "now()"),
    ("yy_none", "''", True, "now()"), ("yy_old", "''", True, "null"), ("yy_off", "''", False, "now()"),
):
    sql(f"""with n as (insert into "user"(username,email,password,active,confirmed_at,fs_uniquifier)
              values('{name}','{name}@Example.com','{HASH}',{active},{confirmed},'{name}') returning id)
            insert into user_role select n.id,r.id from n,role r where r.name in ({roles})""")
uid = lambda name: int(sql(f"""select id from "user" where username='{name}'"""))

socketserver.ThreadingTCPServer.allow_reuse_address = True
smtp = socketserver.ThreadingTCPServer(("127.0.0.1", 55021), Smtp)
turnstile = http.server.ThreadingHTTPServer(("127.0.0.1", 55022), Turnstile)
for server in (smtp, turnstile):
    threading.Thread(target=server.serve_forever, daemon=True).start()

log = open(DIR + "/run/accounts.log", "w")
MAIL = dict(SMTP_SERVER="127.0.0.1", SMTP_PORT="55021", SMTP_TLS="none", SMTP_FROM="Repo <repo@example.com>", PUBLIC_URL="https://repo.example/")
BOTS = dict(TURNSTILE_SITE_KEY="site", TURNSTILE_SECRET_KEY="secret", TURNSTILE_VERIFY_URL="http://127.0.0.1:55022/", TURNSTILE_HOSTNAME="example.com")

process = start()
try:
    check("nothing offered without settings", call("GET", "/api/settings")[1] == {"mail": False, "registration": False, "turnstile_site_key": None})
    check("no mail without settings", call("POST", "/newreset", {"email": "x@example.com"})[0] == 503)
    check("registration closed without settings", call("POST", "/register", {"username": "yy_x", "email": "x@example.com", "password": "x" * 8})[0] == 503)
finally:
    process.terminate()
    process.wait()

process = start(**MAIL, **BOTS)
try:
    # login
    s, admin = login("yy_admin")
    check("admin login", s == 200, admin)
    s, none = login("yy_none")
    check("login without roles", s == 200 and call("GET", "/api/profile", token=none)[1]["roles"] == [], none)
    check("inactive user cannot log in", login("yy_off")[0] == 401)
    check("existing account without confirmation still can", login("yy_old")[0] == 200)
    check("address in other case", call("POST", "/login", {"email": "YY_ADMIN@example.com", "password": "s3cret"})[0] == 200)
    check("unknown user looks like a wrong password", login("yy_nobody") == login("yy_admin", "wrong") and login("yy_nobody")[0] == 401)
    check("login limit", [call("POST", "/login", {"username": "yy_nobody", "password": ""}, ip="192.0.2.1")[0] for _ in range(21)][-2:] == [401, 429])

    # registration
    new = {"username": "yy_new", "email": "yy_new@example.com", "password": "pässwörd1", "turnstile": "human"}
    register = lambda **change: call("POST", "/register", {**new, **change})
    for title, change in {
        "short username": {"username": "yy"}, "long username": {"username": "y" * 51}, "bad address": {"email": "nope"},
        "line break in address": {"email": "a@example.com\r\nBcc: b@example.com"}, "short password": {"password": "1234567"},
        "honeypot": {"website": "x"}, "no bot check": {"turnstile": ""}, "failed bot check": {"turnstile": "bot"},
    }.items():
        s, b = register(**change)
        check(f"registration refused: {title}", s == 422, (s, b))
    first = register()
    token = mail_link(1, "confirm")
    check("registration sends a link", first[0] == 200 and token and mails[-1]["to"] == new["email"], (first, mails))
    check("new account is inactive and unconfirmed", sql("""select active, confirmed_at is null, length(fs_uniquifier) from "user" where username='yy_new'""") == "f|t|32")
    check("taken username or address: same answer", register() == first and register(username="yy_new2") == first and register(email="other@example.com") == first and register(username="yy_new3", email="YY_NEW@example.com") == first)
    check("no account was added", sql("""select count(*) from "user" where username like 'yy_new%'""") == "1")
    check("new account cannot log in", login("yy_new", new["password"])[0] == 401)
    s, b = call("POST", "/api/user/action/activate", {"ids": [uid("yy_new")]}, admin)
    check("not activated before confirmation", s == 409 and "yy_new" in b, (s, b))
    unknown = call("POST", "/newconfirm", {"email": "nobody@example.com"})
    check("resend link", call("POST", "/newconfirm", {"email": new["email"]}) == unknown and unknown[0] == 200 and mail_link(2, "confirm"), unknown)
    check("confirmation link is no login or reset", call("GET", "/api/profile", token=token)[0] == 401 and call("POST", "/reset", {"token": token, "password": "x" * 8, "password_confirmation": "x" * 8})[0] == 422)
    check("forged link refused", call("POST", "/confirm", {"token": token[:-4] + "AAAA"})[0] == 422)
    check("confirm", call("POST", "/confirm", {"token": token})[0] == 200 and sql("""select active, confirmed_at > now() at time zone 'utc' - interval '1 minute' from "user" where username='yy_new'""") == "f|t")
    check("confirmed but inactive cannot log in", login("yy_new", new["password"])[0] == 401)
    check("activate", call("POST", "/api/user/action/activate", {"ids": [uid("yy_new")]}, admin) == (200, 1))
    check("new user logs in", login("yy_new", new["password"])[0] == 200)
    check("new user logs in with other unicode form", login("yy_new", "pa\u0308sswo\u0308rd1")[0] == 200)
    check("spkrepo accepts the new account", spkrepo_login(new["email"], new["password"]) and not spkrepo_login(new["email"], "wrong"))

    # reset
    count = len(mails)
    sql("""update "user" set api_key='key-' || username where username in ('yy_old', 'yy_none')""")
    keys = lambda: sql("""select username || ':' || coalesce(api_key, '') from "user" where username in ('yy_old', 'yy_none') order by 1""").split()
    unknown = call("POST", "/newreset", {"email": "nobody@example.com"})
    check("reset: same answer for unknown and inactive", unknown[0] == 200 and call("POST", "/newreset", {"email": "yy_off@example.com"}) == unknown)
    check("reset sends a link", call("POST", "/newreset", {"email": "yy_old@example.com"}) == unknown)
    token = mail_link(count + 1, "reset")
    check("only the active user gets mail", token and mails[-1]["to"].lower() == "yy_old@example.com", [m["to"] for m in mails])
    session = login("yy_old")[1]
    reset = lambda password, confirmation=None: call("POST", "/reset", {"token": token, "password": password, "password_confirmation": confirmation or password})
    check("reset refused: short", reset("short")[0] == 422)
    check("reset refused: no match", reset("longenough", "different")[0] == 422)
    check("refused resets keep the API key", keys() == ["yy_none:key-yy_none", "yy_old:key-yy_old"], keys())
    s, b = reset("longenough")
    check("reset", s == 200 and "API key" in b["message"], (s, b))
    check("reset removes the API key, only of this user", keys() == ["yy_none:key-yy_none", "yy_old:"], keys())
    mail_link(count + 2, "x")
    check("owner is told", "changed" in mails[-1]["subject"] and "API key" in mails[-1].get_payload(decode=True).decode() and len(mails) == count + 2)
    check("link works once", reset("another-one")[0] == 422 and login("yy_old", "longenough")[0] == 200)
    check("old password and session stop working", login("yy_old")[0] == 401 and call("GET", "/api/profile", token=session)[0] == 401)
    check("reset also confirms the address", sql("""select confirmed_at is not null from "user" where username='yy_old'""") == "t")
    check("spkrepo accepts the reset password", spkrepo_login("yy_old@Example.com", "longenough"))
    check("reset limit", [call("POST", "/newreset", {"email": "x@example.com"}, ip="192.0.2.2")[0] for _ in range(11)][-2:] == [200, 429])

    # change
    change = lambda token, old, new: call("POST", "/api/profile/password", {"password": old, "new_password": new}, token)
    check("change refused: wrong, same or short", [change(none, *p)[0] for p in (("wrong", "longenough"), ("s3cret", "s3cret"), ("s3cret", "short"))] == [422] * 3)
    s, fresh = change(none, "s3cret", "longenough")
    check("change password", s == 200 and call("GET", "/api/profile", token=fresh)[0] == 200 and login("yy_none", "longenough")[0] == 200, fresh)
    check("change keeps the API key", keys()[0] == "yy_none:key-yy_none", keys())
    check("other sessions end", call("GET", "/api/profile", token=none)[0] == 401)

    # users
    pkg, dev = login("yy_pkg")[1], login("yy_dev")[1]
    users = call("GET", "/api/user?q=yy_", token=admin)[1]
    check("user list with roles", {u["username"]: u["roles"] for u in users}["yy_admin"] == ["admin"] and "password" not in users[0] and [u["active"] for u in users] == sorted((u["active"] for u in users), reverse=True), users)
    check("search by address", [u["username"] for u in call("GET", "/api/user?q=yy_dev@", token=admin)[1]] == ["yy_dev"])
    check("roles", [r["name"] for r in call("GET", "/api/role", token=admin)[1]] == ["admin", "package_admin", "developer"])
    forbidden = [("GET", "/api/user", None), ("GET", "/api/role", None), ("PUT", "/api/user", {"id": uid("yy_dev"), "username": "yy_dev", "roles": ["admin"], "active": True}),
                 ("POST", "/api/user/action/activate", {"ids": [1]}), ("DELETE", f"/api/user/{uid('yy_none')}", None)]
    check("only admins manage users", all(call(m, p, b, t)[0] == 403 for m, p, b in forbidden for t in (pkg, dev)) and all(call(m, p, b)[0] == 401 for m, p, b in forbidden))
    edit = lambda **c: call("PUT", "/api/user", {"id": uid("yy_dev"), "username": "yy_dev", "roles": ["developer"], "active": True, **c}, admin)
    check("give role", edit(roles=["developer", "admin"])[0] == 200 and call("GET", "/api/role", token=dev)[0] == 200)
    check("take role, at once", edit()[0] == 200 and call("GET", "/api/role", token=dev)[0] == 403)
    check("edit refused", [edit(username="yy_admin")[0], edit(username=" ")[0], edit(roles=["nope"])[0], edit(id=2**31 - 1)[0]] == [409, 422, 409, 404])
    check("nothing half done", sql(f"select string_agg(r.name,',') from user_role join role r on r.id=role_id where user_id={uid('yy_dev')}") == "developer")
    check("deactivation ends the session", call("POST", "/api/user/action/deactivate", {"ids": [uid("yy_dev")]}, admin)[0] == 200 and call("GET", "/api/profile", token=dev)[0] == 401)
    call("POST", "/api/user/action/activate", {"ids": [uid("yy_dev")]}, admin)
    admins = [int(i) for i in sql("select user_id from user_role join role on role.id=role_id where name='admin'").split()]
    s, b = call("POST", "/api/user/action/deactivate", {"ids": admins}, admin)
    check("an administrator has to remain", s == 409 and call("GET", "/api/role", token=admin)[0] == 200, (s, b))

    # packages
    ids = lambda *names: [uid(n) for n in names]
    s, b = call("POST", "/api/package", {"name": "yy-pkg", "author_id": uid("yy_pkg"), "maintainers": ids("yy_dev", "yy_none")}, pkg)
    listed = lambda: [(p["author"] and p["author"]["username"], [m["username"] for m in p["maintainers"]]) for p in call("GET", "/api/admin/package?q=yy-pkg", token=pkg)[1]]
    check("create package with people", s == 200 and listed() == [("yy_pkg", ["yy_dev", "yy_none"])], (s, b, listed()))
    put = lambda **c: call("PUT", "/api/package", {"id": b["id"], "author_id": None, "maintainers": ids("yy_old"), **c}, pkg)
    check("change people", put()[0] == 200 and listed() == [(None, ["yy_old"])], listed())
    check("unknown user or package", [put(maintainers=[2**31 - 1])[0], put(author_id=2**31 - 1)[0], put(id=2**31 - 1)[0]] == [422, 422, 404] and listed() == [(None, ["yy_old"])])
    dev = login("yy_dev")[1]
    check("developers cannot", [call("PUT", "/api/package", {"id": b["id"], "author_id": None, "maintainers": ids("yy_dev")}, dev)[0], call("GET", "/api/username", token=dev)[0], call("GET", "/api/admin/package", token=dev)[0]] == [403] * 3)
    check("delete user", call("DELETE", f"/api/user/{uid('yy_old')}", token=admin) == (200, 1) and listed() == [(None, [])])
finally:
    process.terminate()
    process.wait()
    cleanup()
text = open(DIR + "/run/accounts.log").read()
check("no panics or errors", "panicked" not in text and "ERROR" not in text.replace("Mail needs SMTP_SERVER", "").replace("ERROR ruspk::api::account", ""), text[-600:])
print("FAILED" if failed else "ALL PASSED")
sys.exit(failed > 0)
