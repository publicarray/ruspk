"""Publishing, admin, storage and statistics tests against spkrepo. See README.md."""
import base64,gzip,hashlib,http.server,io,json,os,re,shutil,subprocess,sys,tarfile,threading,time,urllib.request as u,urllib.error
S=os.environ.get('COMPAT_DIR','/tmp/ruspk-compat')
REPO=os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
BIN=os.environ.get('RUSPK_BIN',REPO+'/target/release/ruspk')
DATA=S+'/run/e2e-data'; shutil.rmtree(DATA,ignore_errors=True)
HASH=open(REPO+'/server/tests/flask_hashes.txt').readline().strip()
fails=0
def check(name,ok,info=''):
    global fails
    if not ok: fails+=1
    print(('ok   ' if ok else 'FAIL ')+name+('' if ok else '  '+str(info)[:600]))
def sql(q):
    r=subprocess.run(['docker','exec','-i','ruspk-compat-pg','psql','-U','ruspk','-d','spkrepo','-qAt','-v','ON_ERROR_STOP=1'],input=q,capture_output=True,text=True)
    if r.returncode: raise SystemExit(r.stderr)
    return r.stdout.strip()
def req(url,data=None,method=None,headers={}):
    try:
        with u.urlopen(u.Request(url,data=data,method=method,headers=headers),timeout=30) as r: return r.status,r.read()
    except urllib.error.HTTPError as e: return e.code,e.read()
def cleanup():
    sql("""delete from build_architecture where build_id in (select b.id from build b join version v on v.id=b.version_id join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from build_description where build_id in (select b.id from build b join version v on v.id=b.version_id join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from buildmanifest where build_id in (select b.id from build b join version v on v.id=b.version_id join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from download_stat where package_id in (select id from package where name like 'zz-%');
    delete from build where version_id in (select v.id from version v join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from icon where version_id in (select v.id from version v join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from displayname where version_id in (select v.id from version v join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from version_service_dependency where version_id in (select v.id from version v join package p on p.id=v.package_id where p.name like 'zz-%');
    delete from version where package_id in (select id from package where name like 'zz-%');
    delete from package_user_maintainer where package_id in (select id from package where name like 'zz-%');
    delete from package where name like 'zz-%';""")
def setup():
    cleanup()
    sql("delete from user_role where user_id in (select id from \"user\" where username like 'zz_%'); delete from package_user_maintainer where user_id in (select id from \"user\" where username like 'zz_%'); delete from \"user\" where username like 'zz_%';")
    for n,roles,active in (('zz_admin',"'admin','package_admin','developer'",True),('zz_dev',"'developer'",True),('zz_none',"'x'",True),('zz_off',"'package_admin','developer'",False)):
        sql(f"""with n as (insert into "user"(username,email,password,api_key,active,confirmed_at,fs_uniquifier) values('{n}','{n}@example.invalid','{HASH}','key-{n}',{active},now(),'{n}') returning id) insert into user_role select n.id,r.id from n,role r where r.name in ({roles})""")
def spk(name='zz-demo',ver='1.2-3',arch='apollolake avoton',fw='7.0-40000',extra='',files=(),desc='Demo thing',raw=None):
    info=raw if raw is not None else f'package="{name}"\nversion="{ver}"\narch="{arch}"\ndisplayname="Demo"\ndisplayname_fre="Démo"\ndescription="{desc}"\ndescription_ger="Ein Ding"\nos_min_ver="{fw}"\nmaintainer="me"\n{extra}'
    b=io.BytesIO()
    with tarfile.open(fileobj=b,mode='w',format=tarfile.USTAR_FORMAT) as t:
        for n,c in [('INFO',info.encode()),('package.tgz',b'x'*3000),('PACKAGE_ICON.PNG',b'png72'),('PACKAGE_ICON_256.PNG',b'png256'),('scripts/start',b'#!/bin/sh')]+list(files):
            ti=tarfile.TarInfo(n.rstrip('/')); ti.mtime=1
            if n.endswith('/'): ti.type=tarfile.DIRTYPE; t.addfile(ti)
            else: ti.size=len(c); t.addfile(ti,io.BytesIO(c))
    return b.getvalue()
ROWS="""select json_build_object('p',p.name,'author',a.username,'v',to_jsonb(v)-'id'-'package_id'-'insert_date','b',to_jsonb(b)-'id'-'version_id'-'insert_date','archs',(select json_agg(x.code order by x.code) from build_architecture ba join architecture x on x.id=ba.architecture_id where ba.build_id=b.id),
'dn',(select json_agg(l.code||d.displayname order by l.code) from displayname d join language l on l.id=d.language_id where d.version_id=v.id),'desc',(select json_agg(l.code||d.description order by l.code) from build_description d join language l on l.id=d.language_id where d.build_id=b.id),
'icons',(select json_agg(i.size||i.path order by i.size) from icon i where i.version_id=v.id),'svc',(select json_agg(s.code order by s.code) from version_service_dependency d join service s on s.id=d.service_id where d.version_id=v.id),'m',(select to_jsonb(m)-'id'-'build_id' from buildmanifest m where m.build_id=b.id))
from package p join version v on v.package_id=p.id join build b on b.version_id=v.id left join "user" a on a.id=p.author_user_id where p.name like 'zz-%' order by p.name,v.version,b.path"""
def rows():
    out=[json.loads(l) for l in sql(ROWS).splitlines()]
    for r in out:
        for k in('conf_dependencies','conf_conflicts'):
            if r['m'][k]: r['m'][k]=json.loads(r['m'][k])
    return out
conf=[('conf/',b''),('conf/PKG_DEPS',b'[git]\ndsm_min_ver=6.0\nPkg_min_ver = 2:3\n'),('conf/privilege',b'{"defaults":{"run-as":"package"}}')]
wiz=[('WIZARD_UIFILES/',b''),('WIZARD_UIFILES/install_uifile_fre',b'[]'),('LICENSE',b'GPL\n')]
tgz=hashlib.md5(b'x'*3000).hexdigest()
A,D='key-zz_admin','key-zz_dev'
CASES=[('no key','bad',spk()),('no role','key-zz_none',spk()),('disabled user','key-zz_off',spk()),('empty body',A,b''),('garbage',A,b'nope'*400),
 ('developer cannot create',D,spk()),('create',A,spk(extra='install_dep_services="mysql"\nchangelog="fixed"\ninstall_dep_packages="git>1"\nchecksum="%s"\n'%tgz)),
 ('duplicate',A,spk(extra='install_dep_services="mysql"\n')),('developer not maintainer',D,spk(arch='x86',extra='install_dep_services="mysql"\n')),
 ('MAINTAIN',None,None),('maintainer adds build',D,spk(arch='88f6281 x86',extra='install_dep_services="mysql"\nstartable="no"\n',desc='Other')),
 ('metadata mismatch',A,spk(arch='monaco')),('newer firmware ok',A,spk(fw='7.2-64561',extra='install_dep_services="mysql"\n')),
 ('conf and wizards',A,spk('zz-conf',extra='support_conf_folder="yes"\nos_max_ver="7.1-42661"\n',files=conf+wiz)),
 ('overlapping range',A,spk('zz-conf',fw='7.0-41890',extra='support_conf_folder="yes"\n',files=conf+wiz)),
 ('max below min',A,spk('zz-x',extra='os_max_ver="6.2-25556"\n')),('unknown arch',A,spk('zz-x',arch='nope')),('unknown firmware',A,spk('zz-x',fw='7.0-40001')),('bad firmware',A,spk('zz-x',fw='banana')),
 ('no firmware',A,spk('zz-x',raw='package="zz-x"\nversion="1-1"\narch="x86"\ndisplayname="a"\ndescription="b"\n')),
 ('bad version',A,spk('zz-x',ver='12')),('unknown service',A,spk('zz-x',extra='install_dep_services="nope"\n')),('unknown language',A,spk('zz-x',extra='displayname_xxx="a"\n')),('unknown desc language',A,spk('zz-x',extra='description_xxx="a"\n')),
 ('already signed',A,spk('zz-x',files=[('syno_signature.asc',b'sig')])),('bad checksum',A,spk('zz-x',extra='checksum="00"\n')),('path in name',A,spk('../zz')),('missing keys',A,spk(raw='package="zz-x"\n')),
 ('bad json',A,spk('zz-x',extra='support_conf_folder="yes"\n',files=[('conf/',b''),('conf/resource',b'{')])),('no conf dir',A,spk('zz-x',extra='support_conf_folder="yes"\n')),('noarch',A,spk('zz-na',arch='noarch',extra='report_url="https://example.invalid"\n'))]
def run_cases(url):
    out=[]
    for n,k,d in CASES:
        if n=='MAINTAIN':
            sql("insert into package_user_maintainer select p.id,x.id from package p,\"user\" x where p.name='zz-demo' and x.username='zz_dev'"); continue
        s,b=req(url,d,'POST',{'Authorization':'Basic '+base64.b64encode((k+':').encode()).decode(),'Content-Type':'application/octet-stream'})
        try: b=json.loads(b)
        except ValueError: b=b.decode()[:80]
        out.append((n,s,b))
    return out,rows()
def start(port,**env):
    e=dict(os.environ,DATABASE_URL='postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo',PORT=str(port),STORAGE_PATH=DATA,PGP_KEY_PATH='none',URL='http://x',CACHE_TTL='1800',RUST_LOG='error',PASSWORD_SALT='password-salt',**env) if 'PGP_KEY_PATH' not in env else dict(os.environ,**{**dict(DATABASE_URL='postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo',PORT=str(port),STORAGE_PATH=DATA,URL='http://x',CACHE_TTL='1800',RUST_LOG='error',PASSWORD_SALT='password-salt'),**env})
    os.makedirs(DATA,exist_ok=True)
    p=subprocess.Popen([BIN],env=e,cwd=S+'/run',stderr=open(S+'/run/e2e.log','a')); time.sleep(1); return p
open(S+'/run/e2e.log','w').close()
setup()
up,uprows=run_cases('http://127.0.0.1:55001/api/packages')
cleanup()
p=start(55010)
try:
    me,merows=run_cases('http://127.0.0.1:55010/api/packages')
    for a,b in zip(me,up):
        if a[0]=='disabled user': check('upload: disabled user refused',a[1]==401 and b[1]==403); continue
        same=a[1]==b[1]
        check(f'upload: {a[0]} -> {b[1]}',same,(a,b))
        if same and a[1]==201: check('   same response',a[2]==b[2],(a,b))
        elif same and a[1]!=401:
            x,y=(z[2].get('message') if isinstance(z[2],dict) else z[2] for z in(a,b))
            if x!=y: print('       message differs:',repr(x)[:170],'|',repr(y)[:170])
    check(f'database rows identical ({len(uprows)} builds)',merows==uprows)
    if merows!=uprows:
        for a,b in zip(merows,uprows):
            for k in a:
                if a[k]!=b[k]: print('     ',a['p'],k,a[k],'|',b[k])
    check('files on disk',sorted(os.listdir(DATA+'/zz-demo/3'))[:2]==['icon_256.png','icon_72.png'] and not os.path.exists(DATA+'/zz-x'),os.listdir(DATA))
finally: p.terminate(); p.wait()

# signing + object storage + admin API
class TS(http.server.BaseHTTPRequestHandler):
    ok=True
    def do_POST(s):
        b=s.rfile.read(int(s.headers['content-length'])); m=re.search(rb'-----BEGIN PGP SIGNATURE.*?END PGP SIGNATURE-----\n?',b,re.S)
        s.send_response(200 if TS.ok else 500); s.end_headers(); s.wfile.write(m.group(0) if m else b'')
    def log_message(*a): pass
ts=http.server.ThreadingHTTPServer(('127.0.0.1',55011),TS); threading.Thread(target=ts.serve_forever,daemon=True).start()
purged=[]
class CDN(http.server.BaseHTTPRequestHandler):
    def do_PURGE(s): purged.append((s.path,s.headers['Fastly-Key'])); s.send_response(200); s.send_header('Content-Length','0'); s.end_headers()
    def log_message(*a): pass
cdn=http.server.ThreadingHTTPServer(('127.0.0.1',55012),CDN); threading.Thread(target=cdn.serve_forever,daemon=True).start()
def purges(path):
    """Was exactly this file purged since the last call? Purges run in the background."""
    for _ in range(30):
        if len(purged)>1: break
        time.sleep(.1)
    got=sorted(purged); purged.clear()
    return path is None and not got or got==sorted([('/'+path,'cdn-key'),('/'+path.replace('[','%5B').replace(']','%5D'),'cdn-key')])
B3=S+'/run/s3'
for b_ in('pkgs','logs'): shutil.rmtree(B3+'/'+b_,ignore_errors=True); os.makedirs(B3+'/'+b_)
os.makedirs(B3+'/logs/logs')
class R: pass
def mc(*a):
    o=R(); d=B3+'/'+a[-1][2:]; o.stdout='\n'.join(os.path.join(x,f) for x,_,fs in os.walk(d) for f in fs).replace(B3,''); return o
s3=dict(STORAGE_TYPE='s3',STORAGE_S3_API='http://127.0.0.1:55900',STORAGE_S3_REGION='us-east-1',STORAGE_S3_BUCKET='pkgs',STORAGE_S3_ID='minio',STORAGE_S3_SECRET_KEY='minio12345')
p=start(55010,PGP_KEY_PATH=S+'/testkey.pem',GNUPG_TIMESTAMP_URL='http://127.0.0.1:55011/',CDN_PURGE_TOKEN='cdn-key',PACKAGES_CDN_HOST='http://127.0.0.1:55012',**s3)
B='http://127.0.0.1:55010'
def login(name,pw='s3cret'):
    s,b=req(B+'/login',json.dumps({'username':name,'password':pw}).encode(),'POST',{'Content-Type':'application/json'}); return s,(json.loads(b) if s==200 else None)
def api(tok,method,path,body=None):
    s,b=req(B+path,json.dumps(body).encode() if body is not None else None,method,{'Authorization':'Bearer '+tok,'Content-Type':'application/json'})
    try: return s,json.loads(b)
    except ValueError: return s,b
def post(k,d): return req(B+'/api/packages',d,'POST',{'Authorization':'Basic '+base64.b64encode((k+':').encode()).decode()})
nas=lambda: {x['package']:x for x in json.loads(req(B+'/nas?arch=apollolake&build=72806&language=enu&major=7')[1])['packages']}
try:
    TS.ok=False; s,b=post(A,spk('zz-sig')); check('timestamp failure -> 500, nothing stored',s==500 and sql("select count(*) from package where name='zz-sig'")=='0' and not os.path.exists(DATA+'/zz-sig'),(s,b))
    TS.ok=True; s,b=post(A,spk('zz-sig',files=wiz)); check('signed upload',s==201,(s,b))
    bid,path,md5,size=sql("select b.id,b.path,b.md5,b.size from build b where signed and path like 'zz-sig%'").split('|'); bid=int(bid)
    raw=open(DATA+'/'+path,'rb').read()
    check('md5 and size match signed file',hashlib.md5(raw).hexdigest()==md5 and len(raw)==int(size))
    r=subprocess.run(['docker','run','--rm','-i','ghcr.io/synocommunity/spkrepo:v0.9.7','python','-c','''
import sys,io,re,tarfile
from spkrepo.adapters.spk_io import SPK
d=io.BytesIO(sys.stdin.buffer.read()); s=SPK(d); print(s.signature is not None, s.info["package"])
names=sorted(tarfile.open(fileobj=d).getnames()); print(names)
'''],input=raw,capture_output=True); check('spkrepo reads the signed file',b'True zz-sig' in r.stdout,r.stderr[-300:])
    t=tarfile.open(fileobj=io.BytesIO(raw)); g=lambda n:t.extractfile(n).read()
    open(S+'/run/plain','wb').write(b''.join(map(g,['INFO','LICENSE','PACKAGE_ICON.PNG','PACKAGE_ICON_256.PNG','WIZARD_UIFILES/install_uifile_fre','package.tgz','scripts/start']))); open(S+'/run/sig','wb').write(g('syno_signature.asc'))
    r=subprocess.run(['gpg','--homedir',S+'/gpg','--verify',S+'/run/sig',S+'/run/plain'],capture_output=True); check('gpg verifies the signature',r.returncode==0,r.stderr)
    check('bad password rejected',login('zz_admin','no')[0]==401); check('disabled user rejected',login('zz_off')[0]==401)
    s,adm=login('zz_admin'); check('login with spkrepo password hash',s==200,s); s,dev=login('zz_dev'); check('developer login',s==200)
    act=lambda tok,a,ids: api(tok,'POST','/api/build/action/'+a,{'ids':ids})
    check('no token',api('x','POST','/api/build/action/activate',{'ids':[bid]})[0]==401)
    check('not listed before activation','zz-sig' not in nas())
    s,b=act(dev,'activate',[bid]); check('developer cannot touch others packages',(s,b)==(200,[]),(s,b))
    check('developer cannot delete',api(dev,'DELETE',f'/api/build/{bid}')[0]==403)
    s,b=act(adm,'activate',[bid]); check('activate moves to object storage',s==200 and b[0]['status']=='ok' and not os.path.exists(DATA+'/'+path) and os.path.exists(DATA+'/'+path+'.json') and path.split('/')[-1] in mc('ls','-r','m/pkgs').stdout,(s,b,mc('ls','-r','m/pkgs').stdout))
    check('CDN purged after upload',purges(path),purged)
    check('listed right after activation','zz-sig' in nas())
    check('sidecar readable by spkrepo format',json.load(open(DATA+'/'+path+'.json'))['calculated']['md5']==md5)
    sql(f"update version set maintainer='wrong' where id=(select version_id from build where id={bid}); update build set md5='x' where id={bid}")
    s,b=act(adm,'resync_info',[bid]); check('resync info from sidecar',sql(f"select maintainer,b.md5=\'{md5}\',install_wizard,signed from build b join version v on v.id=b.version_id where b.id={bid}")=='me|t|t|t',(b,))
    check('rehome refused while active',act(adm,'rehome',[bid])[1][0]['status']=='error')
    check('deactivate',act(adm,'deactivate',[bid])[1][0]['status']=='ok' and 'zz-sig' not in nas())
    b=act(adm,'rehome',[bid])[1]; check('rehome',b[0]['status']=='ok' and open(DATA+'/'+path,'rb').read()==raw and not os.path.exists(DATA+'/'+path+'.json') and 'zz' not in mc('ls','-r','m/pkgs').stdout,b)
    check('CDN purged after rehome',purges(path),purged)
    b=act(adm,'unsign',[bid])[1]; new=open(DATA+'/'+path,'rb').read(); check('unsign',b[0]['status']=='ok' and 'syno_signature.asc' not in tarfile.open(fileobj=io.BytesIO(new)).getnames() and sql(f'select signed,md5 from build where id={bid}')=='f|'+hashlib.md5(new).hexdigest(),b)
    b=act(adm,'activate',[bid])[1]; check('unsigned cannot be activated when signing is on',b[0]['status']=='error',b)
    s,b=api(adm,'PUT','/api/build/active',{'id':bid,'active':True}); check('same via old endpoint -> 409',s==409,(s,b))
    b=act(adm,'sign',[bid])[1]; check('sign again',b[0]['status']=='ok' and sql(f'select signed from build where id={bid}')=='t',b)
    check('sign twice is skipped',act(adm,'sign',[bid])[1][0]['status']=='skipped')
    sql(f"update build set md5='x',size=1 where id={bid}"); act(adm,'resync_file',[bid]); check('resync file',sql(f'select md5,size from build where id={bid}').split('|')[0]==hashlib.md5(open(DATA+'/'+path,'rb').read()).hexdigest())
    sql(f"update build_description set description='x' where build_id={bid}; delete from icon where path like 'zz-sig%'"); b=act(adm,'resync_info',[bid])[1]; check('resync info from archive',sql(f"select count(*) from build_description where build_id={bid} and description<>'x'")=='2' and sql("select count(*) from icon where path like 'zz-sig%'")=='2',b)
    for path_ in('/api/package?q=zz','/api/version?q=Demo','/api/build?q=zz','/api/package/zz-sig'):
        s,b=api(adm,'GET',path_); check('GET '+path_,s==200 and b,(s,b))
    for path_ in('/api/user','/api/architecture','/api/firmware','/api/screenshot','/api/profile'):
        s,b=api(adm,'GET',path_); check('GET '+path_,s==200,(s,b))
    s,b=api(adm,'POST','/api/package',{'name':'../evil'}); check('path in package name refused',s==422,(s,b))
    check('unknown package -> 404',api(adm,'GET','/api/package/nope')[0]==404)
    check('duplicates refused',all(api(adm,'POST',p_,d)[0]==409 for p_,d in (('/api/architecture',{'code':'noarch'}),('/api/firmware',{'version':'7.2','build':72806}),('/api/package',{'name':'zz-sig'}))))
    # API key and screenshots
    s,b=api(dev,'POST','/api/profile/api_key',{}); key=sql("""select api_key from "user" where username='zz_dev'"""); check('new API key',s==200 and b['api_key']==key and re.fullmatch('[0-9a-f]{64}',key),(s,b))
    def shot(token,name,content=b'\x89PNG\r\n\x1a\nx',package='zz-sig'):
        return req(B+f'/api/screenshot?package={package}&filename={name}',content,'POST',{'Authorization':'Bearer '+token})
    s,b=shot(adm,'A.PNG'); check('add screenshot',s==201 and open(DATA+'/zz-sig/screenshot_1.png','rb').read()==b'\x89PNG\r\n\x1a\nx',(s,b)); sid=json.loads(b)['id']
    check('next screenshot gets a new name',json.loads(shot(adm,'a.png')[1])['path']=='zz-sig/screenshot_2.png')
    check('screenshot: developer refused',shot(dev,'a.png')[0]==403); check('screenshot: no login refused',shot('x','a.png')[0]==401)
    check('screenshot: not an image',shot(adm,'a.png',b'<html>')[0]==422); check('screenshot: unknown package',shot(adm,'a.png',package='../x')[0]==422)
    act(adm,'activate',[bid]); check('screenshot in package list',b'zz-sig/screenshot_1.png' in req(B+'/nas?arch=apollolake&build=72806&language=enu')[1])
    s,b=api(adm,'DELETE',f'/api/screenshot/{sid}'); check('delete screenshot with file',s==200 and not os.path.exists(DATA+'/zz-sig/screenshot_1.png') and b'zz-sig/screenshot_1.png' not in req(B+'/nas?arch=apollolake&build=72806&language=enu')[1],(s,b))
    # log ingestion
    url='/'+path.replace('[','%5B').replace(']','%5D')
    line=lambda **k: json.dumps({'url':url,'response_status':200,'arch':'apollolake','build':'72806','timestamp':'2026-12-30T10:00:00+0000',**k})
    log='\n'.join([line(),line(),line(arch='',build=''),line(response_status=404),line(response_status=206,range='bytes=5-'),line(url='/nope.spk'),'junk']).encode()
    open(B3+'/logs/logs/a.log.gz','wb').write(gzip.compress(log)); open(B3+'/logs/logs/broken.log.gz','wb').write(b'not gzip')
    e=dict(os.environ,DATABASE_URL='postgresql://ruspk:ruspk@127.0.0.1:55432/spkrepo',LOGS_S3_BUCKET='logs',RUST_LOG='ruspk=info',**s3)
    r=subprocess.run([BIN,'ingest-logs'],env=e,cwd=S+'/run',capture_output=True,text=True)
    got=sql("select architecture_id is not null,coalesce(firmware_build,0),download_source,count from download_stat s join package p on p.id=s.package_id where p.name='zz-sig' order by 1")
    check('ingest from bucket',r.returncode==0 and got=='f|0|manual|1\nt|72806|catalog|2' and sql("select download_count from package_download_counts c join package p on p.id=c.package_id where name='zz-sig'")=='3',(got,r.stderr))
    left=mc('ls','-r','m/logs').stdout; check('processed log removed, broken one kept','a.log.gz' not in left and 'broken.log.gz' in left,left)
    os.makedirs(S+'/run/logdir',exist_ok=True); open(S+'/run/logdir/x.log','wb').write(log); subprocess.run([BIN,'ingest-logs',S+'/run/logdir'],env=e,cwd=S+'/run'); check('ingest from directory adds up',sql("select sum(count) from download_stat s join package p on p.id=s.package_id where p.name='zz-sig'")=='6' and not os.listdir(S+'/run/logdir'))
    # deletes
    act(adm,'activate',[bid]); purges(path); pid=sql("select id from package where name='zz-sig'"); s,b=api(adm,'DELETE',f'/api/package/{pid}'); check('delete package with rows, files and objects',s==200 and sql("select count(*) from package where name='zz-sig'")=='0' and not os.path.exists(DATA+'/zz-sig') and 'zz' not in mc('ls','-r','m/pkgs').stdout,(s,b))
    check('CDN purged after delete',purges(path),purged)
    vid,n=sql("select v.id,count(b.id) from version v join package p on p.id=v.package_id join build b on b.version_id=v.id where p.name='zz-demo' group by 1").split('|'); one=sql(f"select min(id) from build where version_id={vid}")
    s,b=api(adm,'DELETE',f'/api/build/{one}'); check('delete one build',s==200 and sql(f"select count(*) from build where version_id={vid}")==str(int(n)-1),(s,b))
    s,b=api(adm,'DELETE','/api/version',{'id':int(vid)}); check('delete version',s==200 and sql(f"select count(*) from version where id={vid}")=='0' and os.listdir(DATA+'/zz-demo')==[],(s,b))
    check('local files are not purged',purges(None),purged)
    check('server still healthy',req(B+'/nas?arch=apollolake&build=72806&language=enu')[0]==200)
finally: p.terminate(); p.wait(); cleanup()
print('FAILED' if fails else 'ALL PASSED',fails); print(open(S+'/run/e2e.log').read()[-1500:] if fails else '')
sys.exit(fails>0)
