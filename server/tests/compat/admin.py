"""Compare lists, details, dashboard and charts of the admin pages with spkrepo's code
on the same data, and create accounts on an empty database. See README.md."""
import json, os, subprocess, sys, time, urllib.error, urllib.parse, urllib.request
from concurrent.futures import ThreadPoolExecutor

DIR = os.environ.get("COMPAT_DIR", "/tmp/ruspk-compat")
REPO = os.path.abspath(__file__ + "/../../../..")
BIN = os.environ.get("RUSPK_BIN", REPO + "/target/release/ruspk")
HASH = open(REPO + "/server/tests/flask_hashes.txt").readline().strip()  # "s3cret"
DB = "postgresql://ruspk:ruspk@127.0.0.1:55432/"
failed = 0


def check(name, ok, info=""):
    global failed
    failed += not ok
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else f"  {info!r}"[:700]))


def compare(name, ours, theirs):
    different = [(a, b) for a, b in zip(ours, theirs) if a != b]
    check(f"{name} ({len(theirs)})", len(ours) == len(theirs) and not different, (len(ours), len(theirs), different[:1]))


def sql(query, db="spkrepo"):
    command = ["docker", "exec", "-i", "ruspk-compat-pg", "psql", "-U", "ruspk", "-d", db, "-qAt", "-v", "ON_ERROR_STOP=1"]
    r = subprocess.run(command, input=query, capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(r.stderr)
    return r.stdout.strip()


# runs inside the container of spkrepo
SPKREPO = r'''
import json, sys
from wsgi import app
from sqlalchemy.orm import undefer
from spkrepo.ext import db
from spkrepo.models import *
from spkrepo.adapters.admin_repository import *
day = lambda d: d.isoformat()[:10] if d else None
version = lambda v: [v.id, v.package.name, v.upstream_version, v.version, bool(v.beta), v.all_builds_active, v.all_builds_uploaded, v.total_size or None, day(v.insert_date)]
def everything(model, *columns):
    return db.session.execute(db.select(model).options(*[undefer(getattr(model, c)) for c in columns])).scalars().unique().all()
with app.test_request_context():
    out = {}
    counts = ("download_count", "recent_download_count", "target_download_count", "recent_target_download_count")
    out["architecture"] = [[a.code, *(int(getattr(a, c)) for c in counts)] for a in everything(Architecture, *counts)]
    out["firmware"] = [[f.version, f.build, f.type, *(int(getattr(f, c)) for c in counts)] for f in everything(Firmware, *counts)]
    out["service"] = [[s.code] for s in everything(Service)]
    out["package"] = [[p.id, p.name, p.author and p.author.username, sorted(u.username for u in p.maintainers), int(p.download_count),
                       int(p.recent_download_count), day(p.last_download_date), not p.has_active_builds, day(p.insert_date)]
                      for p in everything(Package, "download_count", "recent_download_count", "last_download_date")]
    out["version"] = [version(v) for v in everything(Version)]
    out["build"] = [[b.id, b.version.package.name, b.version.version, sorted(a.code for a in b.architectures), b.firmware_min.firmware_string,
                     b.publisher and b.publisher.username, b.active, b.signed, b.storage, b.size, day(b.insert_date)] for b in everything(Build)]
    ids = [r[0] for r in db.session.execute(db.select(Version.id).order_by(Version.id.desc()).limit(40)).all()]
    out["details"] = [[v.id, v.report_url, v.distributor, v.maintainer, v.maintainer_url, v.license, int(v.download_count), int(v.recent_download_count),
                       day(v.last_download_date), sorted(s.code for s in v.service_dependencies)]
                      for v in db.session.execute(db.select(Version).where(Version.id.in_(ids)).order_by(Version.id.desc())
                          .options(undefer(Version.download_count), undefer(Version.recent_download_count), undefer(Version.last_download_date))).scalars().unique()]
    for name in ("zz_admin", "zz_dev"):
        user = db.session.execute(db.select(User).filter_by(username=name)).unique().scalar_one()
        privileged = name == "zz_admin"
        numbers = admin_index_stats(privileged, user)
        fw, arch, pkg = admin_download_charts(privileged, user)
        out[name] = [numbers[0], numbers[1], numbers[2], [version(v) + [int(v.recent_download_count)] for v in numbers[3]], int(numbers[4]), numbers[5]]
        out[name + "_charts"] = {k: [sorted(map(list, fw[k])), sorted(map(list, arch[k])), pkg[k]] for k in fw}
    print("JSON" + json.dumps(out))
'''


class Server:
    def __init__(self, port, db):
        self.url = f"http://127.0.0.1:{port}"
        env = dict(os.environ, DATABASE_URL=DB + db, PORT=str(port), STORAGE_PATH=DIR + "/run/admin-data", PGP_KEY_PATH="none",
                   RUST_LOG="error", PASSWORD_SALT="password-salt", JWT_SECRET="test", CACHE_TTL="0")
        os.makedirs(env["STORAGE_PATH"], exist_ok=True)
        self.process = subprocess.Popen([BIN], env=env, cwd=DIR + "/run")
        for _ in range(50):
            try:
                urllib.request.urlopen(self.url + "/api/settings")
                break
            except OSError:
                time.sleep(0.1)

    def call(self, method, path, body=None, token=None):
        headers = {"Content-Type": "application/json", **({"Authorization": "Bearer " + token} if token else {})}
        data = None if body is None else json.dumps(body).encode()
        try:
            with urllib.request.urlopen(urllib.request.Request(self.url + path, data, headers, method=method), timeout=60) as r:
                return r.status, json.loads(r.read())
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode()

    def login(self, name, password="s3cret"):
        status, token = self.call("POST", "/login", {"username": name, "password": password})
        return token if status == 200 else None


def cleanup():
    sql("""delete from package_user_maintainer where user_id in (select id from "user" where username like 'zz_%');
           delete from user_role where user_id in (select id from "user" where username like 'zz_%');
           delete from "user" where username like 'zz_%'; delete from service where code like 'zz-%'""")


cleanup()
for name, roles in (("zz_admin", "'admin','package_admin','developer'"), ("zz_dev", "'developer'"), ("zz_none", "''")):
    sql(f"""with n as (insert into "user"(username,email,password,active,confirmed_at,fs_uniquifier)
              values('{name}','{name}@example.com','{HASH}',true,now(),'{name}') returning id)
            insert into user_role select n.id,r.id from n,role r where r.name in ({roles})""")
sql("""insert into package_user_maintainer select p.package_id, u.id from
         (select package_id from package_download_counts order by download_count desc limit 3) p, "user" u where username='zz_dev'""")
server = Server(55030, "spkrepo")
try:
    with ThreadPoolExecutor(4) as pool:
        run = pool.submit(subprocess.run, ["docker", "exec", "-i", "ruspk-compat-spkrepo", "python", "-"], input=SPKREPO, capture_output=True, text=True)
        admin, dev, none = map(server.login, ("zz_admin", "zz_dev", "zz_none"))
        get = lambda path, token=admin: server.call("GET", "/api/admin/" + path, token=token)[1]

        def everything(kind, query="", token=admin):
            rows, page = [], 1
            while True:
                batch = get(f"{kind}?size=100&page={page}&{query}", token)
                rows += batch
                if len(batch) < 100:
                    return rows
                page += 1

        lists = dict(zip(("architecture", "firmware", "service", "package", "version", "build"),
                         pool.map(everything, ("architecture", "firmware", "service", "package", "version", "build"))))
        result = run.result()
    if "JSON" not in result.stdout:
        raise SystemExit(result.stderr[-3000:])
    spkrepo = json.loads(result.stdout.split("JSON", 1)[1])
    day = lambda value: value and value[:10]
    counts = ("nas_count", "recent_nas_count", "build_count", "recent_build_count")
    version = lambda v: [v["id"], v["package"], v["upstream_version"], v["revision"], v["beta"], v["all_builds_active"], v["all_builds_uploaded"], v["total_size"], day(v["insert_date"])]
    shapes = {
        "architecture": lambda r: [r["code"], *(r[c] for c in counts)],
        "firmware": lambda r: [r["version"], r["build"], r["type"], *(r[c] for c in counts)],
        "service": lambda r: [r["code"]],
        "package": lambda r: [r["id"], r["name"], r["author"] and r["author"]["username"], [m["username"] for m in r["maintainers"]], r["download_count"],
                              r["recent_download_count"], r["last_download_date"], r["archived"], day(r["insert_date"])],
        "version": version,
        "build": lambda r: [r["id"], r["package"], r["revision"], r["architectures"], r["firmware"], r["publisher"], r["active"], r["signed"], r["storage"], r["size"], day(r["insert_date"])],
    }
    for kind, shape in shapes.items():
        compare("list of " + kind, sorted(map(shape, lists[kind])), sorted(spkrepo[kind]))
    details = [get(f"version/{row[0]}") for row in spkrepo["details"]]
    compare("version details", [[d["id"], d["report_url"], d["distributor"], d["maintainer"], d["maintainer_url"], d["license"], d["download_count"],
                                 d["recent_download_count"], d["last_download_date"], d["services"]] for d in details], spkrepo["details"])
    for name, token in (("zz_admin", admin), ("zz_dev", dev)):
        d = get("dashboard", token)
        ours = [d["packages"], d["builds"], d["inactive_builds"], [version(v) + [v["recent_download_count"]] for v in d["versions"]], d["recent_downloads"], d["unconfirmed_users"]]
        check(f"dashboard of {name}", ours == spkrepo[name], (ours, spkrepo[name]))
        for period, (firmwares, archs, packages) in spkrepo[name + "_charts"].items():
            d = get(f"downloads?days={period[:-1]}", token)
            pairs = lambda rows: sorted([r["label"], r["count"]] for r in rows)
            check(f"charts of {name}, {period}", pairs(d["firmwares"]) == firmwares and pairs(d["architectures"]) == archs, (d["firmwares"], firmwares))
            # spkrepo has a list of counts for each version, with one entry for each package
            theirs = {name: {v: counts[i] for v, counts in zip(packages["versions"], packages["segments"]) if counts[i]} for i, name in enumerate(packages["packages"])}
            found = {p["label"]: {v["label"]: v["count"] for v in p["versions"]} for p in d["packages"]}
            check(f"packages of {name}, {period}", found == theirs and all(p["count"] == sum(found[p["label"]].values()) >= p["latest"] for p in d["packages"]), (found, theirs))

    # filters, order and neighbours, checked against the complete lists
    builds, versions, packages = lists["build"], lists["version"], lists["package"]
    ids = lambda rows: sorted(r["id"] for r in rows)
    for query, wanted in (
        ("active=false", lambda b: not b["active"]), ("storage=local", lambda b: b["storage"] == "local"), ("arch=geminilake", lambda b: "geminilake" in b["architectures"]),
        ("firmware=7.", lambda b: b["firmware"].startswith("7.")), ("q=git&active=true&arch=x64", lambda b: "git" in b["package"].lower() and b["active"] and any("x64" in a for a in b["architectures"])),
    ):
        check("builds?" + query, ids(everything("build", query)) == ids(filter(wanted, builds)))
    for query, wanted in (("beta=true", lambda v: v["beta"]), ("active=false", lambda v: not v["all_builds_active"]), ("uploaded=true", lambda v: v["all_builds_uploaded"])):
        check("versions?" + query, ids(everything("version", query)) == ids(filter(wanted, versions)))
    check("packages?archived=true", ids(everything("package", "archived=true")) == ids(p for p in packages if p["archived"]))
    sizes = [v["total_size"] or -1 for v in everything("version", "sort=-total_size")]
    check("sorted by size", sizes == sorted(sizes, reverse=True))
    downloads = [p["download_count"] for p in everything("package", "sort=download_count")]
    check("sorted by downloads", downloads == sorted(downloads))
    check("unknown order is ignored", get("build?sort=id;drop") == get("build"))
    check("wildcards and quotes in filters", server.call("GET", "/api/admin/build?q=%27%22%25%5C", token=admin)[0] == 200)
    check("bad filter refused", server.call("GET", "/api/admin/build?active=maybe", token=admin)[0] == 400)
    page = get("build?sort=-size&active=true&size=5")
    d = [get(f"build/{b['id']}?sort=-size&active=true") for b in page[:3]]
    check("neighbours follow the list", d[0]["previous"] is None and d[1]["previous"] == page[0]["id"] and [x["next"] for x in d] == [b["id"] for b in page[1:4]], [(x["previous"], x["next"]) for x in d])
    p = get(f"package/{packages[0]['id']}")
    check("package details have its versions", ids(p["versions"]) == ids(v for v in versions if v["package_id"] == p["id"]))
    one = get(f"downloads?days=90&package={p['id']}")
    check("charts of one package", one["total"] == p["recent_download_count"] or one["total"] == 0, (one["total"], p["recent_download_count"]))

    # access
    mine = {r for r in sql("""select package_id from package_user_maintainer m join "user" u on u.id=m.user_id where username='zz_dev'""").split()}
    check("developer sees own versions and builds only", {str(v["package_id"]) for v in everything("version", token=dev)} == mine and {str(b["package_id"]) for b in everything("build", token=dev)} == mine)
    foreign = next(b for b in builds if str(b["package_id"]) not in mine)
    status = lambda path, token: server.call("GET", "/api/admin/" + path, token=token)[0]
    check("developer cannot open others", status(f"build/{foreign['id']}", dev) == 404 and status(f"version/{foreign['version_id']}", dev) == 404)
    check("developer gets no numbers of others", get(f"downloads?days=90&package={foreign['package_id']}", dev)["total"] == 0)
    check("developer: other lists refused", all(status(k, dev) == 403 for k in ("package", "architecture", "firmware", "service", f"package/{min(mine)}")))
    check("without a role: refused", all(status(k, none) == 403 for k in ("dashboard", "downloads?days=7", "build", "package", "version")))
    check("without a login: refused", all(status(k, None) == 401 for k in ("dashboard", "downloads?days=7", "build", "package/1")))
    check("unknown list and entry", status("nope", admin) == 404 and status("build/999999999", admin) == 404 and status("service/1", admin) == 404)

    # services and validation. The sequence is behind, as after adding a service by hand
    sql("select setval('service_id_seq', greatest(1, (select max(id) - 2 from service)))")
    add = lambda path, body, token=admin: server.call("POST", "/api/" + path, body, token)[0]
    check("add service", add("service", {"code": "zz-web"}) == 200 and "zz-web" in [s["code"] for s in get("service")])
    check("service twice, invalid, or by a developer", [add("service", {"code": "zz-web"}), add("service", {"code": "a b"}), add("service", {"code": ""}), add("service", {"code": "zz-x"}, dev)] == [409, 422, 422, 403])
    check("invalid architecture and firmware", [add("architecture", {"code": "a/b"}), add("firmware", {"version": "7", "build": 1}), add("firmware", {"version": "7.22", "build": 1})] == [422, 422, 422])
    for path in ("dashboard", "downloads?days=90", "architecture", "firmware", "package", "version", "build", f"build/{builds[0]['id']}"):
        start = time.time()
        get(path)
        print(f"     {(time.time() - start) * 1000:5.0f} ms {path}")
finally:
    server.process.terminate()
    server.process.wait()
    cleanup()

# the first account of a new installation
sql("drop database if exists fresh")
sql("create database fresh")
env = dict(os.environ, DATABASE_URL=DB + "fresh", PASSWORD_SALT="password-salt", RUST_LOG="error")
run = lambda *args, text="": subprocess.run([BIN, *args], env=env, input=text, capture_output=True, text=True, cwd=DIR + "/run")
check("migrate an empty database", run("migrate").returncode == 0)
r = run("create-admin", text="\n\nlong enough\n")
check("create-admin asks, with defaults", r.returncode == 0 and "Created administrator admin" in r.stdout and "long enough" not in r.stdout, (r.stdout, r.stderr))
r = run("create-admin", "-u", "other", "-e", "ADMIN@synocommunity.com", "-p", "long enough")
check("existing address: no changes", r.returncode == 0 and "No changes" in r.stdout and sql('select count(*) from "user"', "fresh") == "1", (r.stdout, r.stderr))
r = run("create-user", "--username=reader", "--email=reader@example.com", text="another one\n")
check("create-user", r.returncode == 0, (r.stdout, r.stderr))
refused = [run("create-user", "-u", u, "-e", e, "-p", p).returncode for u, e, p in (("abcd", "no", "long enough"), ("abcd", "a@example.com", "short"), ("a", "a@example.com", "long enough"))]
check("bad input refused", refused == [1, 1, 1] and run("create-admin", "--nope").returncode == 1 and sql('select count(*) from "user"', "fresh") == "2", refused)
server = Server(55031, "fresh")
try:
    token = server.login("admin", "long enough")
    check("the new admin can log in and has all roles", token and sorted(r["name"] for r in server.call("GET", "/api/profile", token=token)[1]["roles"]) == ["admin", "developer", "package_admin"])
    d = server.call("GET", "/api/admin/dashboard", token=token)
    check("dashboard of an empty repository", d[0] == 200 and d[1]["packages"] == 0 and d[1]["versions"] == [] and d[1]["recent_downloads"] == 0, d)
    check("charts of an empty repository", server.call("GET", "/api/admin/downloads?days=7", token=token)[1] == {"total": 0, "architectures": [], "firmwares": [], "packages": []})
    reader = server.login("reader", "another one")
    check("the new user can log in, without roles", reader and server.call("GET", "/api/profile", token=reader)[1]["roles"] == [])
finally:
    server.process.terminate()
    server.process.wait()
    sql("drop database fresh")
print("FAILED" if failed else "ALL PASSED")
sys.exit(failed > 0)
