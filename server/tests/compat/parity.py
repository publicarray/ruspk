"""Compare the catalog of ruspk (:55002) with spkrepo (:55001). See README.md."""
import json,urllib.request as u
import sys
from concurrent.futures import ThreadPoolExecutor
R,Z="http://127.0.0.1:55002","http://127.0.0.1:55001"
codes=json.load(open(sys.argv[1]))
fw=[(86009,7),(72806,7),(64561,7),(42661,7),(40000,7),(39999,6),(25556,6),(24922,6),(15047,6),(7321,6),(5644,5),(5004,5),(4458,5),(3776,4),(1594,3),(9346,1)]
cases=[(a,b,m,"enu","") for a in codes["arch"] for b,m in fw]
cases+=[("apollolake",b,m,l,c) for l in codes["lang"] for b,m in fw[:7] for c in ("","&package_update_channel=beta")]
cases+=[(a,b,None,"enu","") for a in ("apollolake","88f6281","88f6282") for b,_ in fw]
cases+=[("bogus",72806,7,"enu",""),("apollolake",72806,7,"xxx",""),("apollolake","x",7,"enu",""),("apollolake",1,None,"enu","")]
def get(b,path,c):
    a,bd,m,l,x=c
    url=f"{b}{path}?arch={a}&build={bd}&language={l}{x}"+(f"&major={m}" if m else "")
    try:
        with u.urlopen(url,timeout=30) as r: return json.load(r)
    except u.HTTPError as e: return e.code
def norm(r):
    if isinstance(r,int): return r
    p=r["packages"] if isinstance(r,dict) else r
    for x in p:
        x["thumbnail"].sort()
    q=sorted(p,key=lambda x:(x["package"],x["link"]))
    return (type(r).__name__, r.get("keyrings") if isinstance(r,dict) else None, q)
def cmp(c):
    return c,norm(get(R,"/nas",c)),norm(get(Z,"/nas/",c))
bad=0;total=0;entries=0
with ThreadPoolExecutor(5) as ex:
    for c,a,b in ex.map(cmp,cases):
        total+=1
        if not isinstance(b,int): entries+=len(b[2])
        if a!=b:
            bad+=1
            if bad<=8:
                print("DIFF",c)
                if isinstance(a,int) or isinstance(b,int) or a[:2]!=b[:2]: print("   ",str(a)[:150],"|",str(b)[:150]); continue
                A={x["package"]:x for x in a[2]};B={x["package"]:x for x in b[2]}
                print("    missing",sorted(set(B)-set(A))[:5],"extra",sorted(set(A)-set(B))[:5],"len",len(a[2]),len(b[2]))
                n=0
                for k in A.keys()&B.keys():
                    for f in A[k].keys()|B[k].keys():
                        if A[k].get(f,"<none>")!=B[k].get(f,"<none>") and n<4: n+=1;print("    ",k,f,str(A[k].get(f,"<none>"))[:120],"|",str(B[k].get(f,"<none>"))[:120])
print(f"{total} requests compared, {entries} package entries, {bad} differ")
sys.exit(bad>0)
