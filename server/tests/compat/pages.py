"""Compare the package pages with those of spkrepo, for every architecture. See README.md."""
import html, json, os, re, sys, urllib.error, urllib.parse, urllib.request
from concurrent.futures import ThreadPoolExecutor

RUSPK, SPKREPO = "http://127.0.0.1:55002", "http://127.0.0.1:55001"


def fetch(url):
    try:
        with urllib.request.urlopen(url, timeout=60) as r:
            return r.read().decode()
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise


def ours(arch):
    rows, page = [], 1
    while True:
        query = urllib.parse.urlencode({"size": 100, "page": page, **({"arch": arch} if arch else {})})
        batch = json.loads(fetch(f"{RUSPK}/api/package?{query}"))
        rows += batch
        if len(batch) < 100:
            return rows
        page += 1


squeeze = lambda text: " ".join(html.unescape(text).split())


def theirs(arch):
    page = fetch(f"{SPKREPO}/packages?arch={arch or 'all'}")
    cards = page.split('<div class="col-md-4">')[1:]
    return [
        (
            urllib.parse.unquote(re.search(r'href="/package/([^"?]+)', card)[1]),
            squeeze(re.search(r'<h2 class="h5">(.*?)<small', card, re.S)[1]),
            re.search(r"<small[^>]*>v(.*?)</small>", card)[1],
            squeeze(re.search(r"<p>(.*?)</p>", card, re.S)[1]),
            ">Archived<" in card,
        )
        for card in cards
    ]


def details(name):
    page, package = fetch(f"{SPKREPO}/package/{name}"), json.loads(fetch(f"{RUSPK}/api/package/{name}") or "null")
    if page is None or package is None:
        return page is None and package is None
    expected = [re.search(r"<dt>Version (\S+?)(?: |</dt>)", part)[0] and (
        re.search(r"<dt>Version ([^\s<]+)", part)[1], '"badge badge-danger">beta' in part,
        sorted((urllib.parse.unquote(path), active == "success", squeeze(label)) for path, active, label in
               re.findall(r'<a href="[^"]*?/nas/([^"]+)"><span class="badge badge-(\w+)"[^>]*>(.*?)</span>', part, re.S)),
    ) for part in page.split("<dl>")[1:]]
    found = [(f"{v['upstream_version']}-{v['revision']}", v["beta"], sorted(
        (b["path"], b["active"], f"{b['firmware_min']}{'-' + b['firmware_max'] if b['firmware_max'] else ''} {arch}")
        for b in v["builds"] for arch in b["architectures"])) for v in package["versions"]]
    shots = [urllib.parse.unquote(path) for path in re.findall(r'package-screenshot" src="[^"]*?/nas/([^"]+)"', page)]
    if expected == found and shots == package["screenshots"]:
        return True
    for a, b in zip(expected, found):
        if a != b:
            print(name, "spkrepo", str(a)[:300], "\n    ruspk", str(b)[:300])
            break
    else:
        print(name, len(expected), len(found), shots, package["screenshots"])
    return False


bad = 0
archs = [None, *json.loads(fetch(f"{RUSPK}/api/architectures"))]
with ThreadPoolExecutor(4) as pool:
    for arch, a, b in zip(archs, pool.map(ours, archs), pool.map(theirs, archs)):
        # both list archived packages last
        a = [(r["name"], squeeze(r["displayname"]), f"{r['version']}-{r['revision']}", squeeze(r["description"]), r["archived"]) for r in a]
        if a != b:
            bad += 1
            print(arch, len(a), len(b), [x for x in zip(a, b) if x[0] != x[1]][:1] or set(a) ^ set(b))
        if arch is None:
            names = [r[0] for r in b]
    results = list(pool.map(details, names))
bad += results.count(False)
print(f"{len(archs)} lists and {len(names)} package pages compared, {bad} differ")
sys.exit(bad > 0 or not names)
