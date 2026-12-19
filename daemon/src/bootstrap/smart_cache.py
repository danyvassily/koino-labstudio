"""Verified local SSD execution. Drive is an optional backing store for weights only."""
from pathlib import Path
import hashlib, json, os, re, shutil, threading, time, urllib.request
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import urlparse
MIB=1024**2

def valid(path,size,sha):
    if not path.is_file() or path.is_symlink() or (size and path.stat().st_size!=size):return False
    if not sha:return bool(size or path.stat().st_size)
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()==sha.lower()

def fetch(url, dest, size, sha, request, update, cancelled, source=None):
    if valid(dest,size,sha):
        update(dest,size or dest.stat().st_size)
        return 'ssd',0
    dest.parent.mkdir(parents=True,exist_ok=True)
    part=dest.with_suffix(dest.suffix+'.partial')
    if part.is_symlink():raise ValueError('Unsafe partial file')
    start=time.monotonic()
    for attempt in range(3):
        if cancelled():raise InterruptedError('Cancelled')
        offset=part.stat().st_size if part.exists() and size and part.stat().st_size<size else 0
        try:
            if source is not None and source.is_file():
                stream=source.open('rb')
                stream.seek(offset)
                strategy='drive'
            else:
                strategy='https'
                req=request(url)
                if offset:req.add_header('Range',f'bytes={offset}-')
                stream=urllib.request.urlopen(req,timeout=120)
                if stream.status!=206:offset=0
                elif not stream.headers.get('Content-Range','').startswith(f'bytes {offset}-'):
                    stream.close()
                    raise ValueError('Incorrect range')
            with stream,part.open('ab' if offset else 'wb') as out:
                while data:=stream.read(4*MIB):
                    if cancelled():raise InterruptedError('Cancelled')
                    out.write(data)
                    offset+=len(data)
                    if size and offset>size:raise ValueError('Oversized file')
                    update(dest,offset)
            if not valid(part,size,sha):
                if not size or part.stat().st_size>=size:
                    part.unlink(missing_ok=True)
                    source=None
                raise ValueError('Size or SHA-256 mismatch')
            part.replace(dest)
            return strategy,time.monotonic()-start
        except InterruptedError:raise
        except (ValueError,OSError) as exc:
            if attempt==2:raise RuntimeError('Download failed: '+dest.name+' ('+type(exc).__name__+')') from None
            if source:source=None
            time.sleep(attempt+1)

def inventory(root):
    return [dict(name=str(p.relative_to(root)),bytes=p.stat().st_size,partial=p.suffix=='.partial')
        for p in root.rglob('*') if p.is_file() and not p.is_symlink() and p.suffix in ('.gguf','.partial')]

def stage(root,repo,downloads,policy,request):
    if not downloads:raise ValueError('Empty manifest')
    if any(urlparse(url).scheme!='https' for url,*_ in downloads):raise ValueError('HTTPS required')
    hashes=[re.search(r'/resolve/([0-9a-f]{40})/',item[0]) for item in downloads]
    if not repo.startswith('https://') and (not all(hashes) or len({m[1] for m in hashes})!=1):
        raise ValueError('Incomplete HF revision')
    revision=hashes[0][1] if hashes[0] else hashlib.sha256(downloads[0][0].encode()).hexdigest()
    identity=hashlib.sha256(repo.encode()).hexdigest()[:16]
    rel=Path(identity)/revision
    drive=Path('/content/drive/MyDrive/KOINO-labstudio/models') if os.getenv('KOINO_DRIVE_CACHE')=='1' and Path('/content/drive/MyDrive').is_dir() else None
    local=root/rel
    local.mkdir(parents=True,exist_ok=True)
    pairs=[(local/Path(name).name,url,size,sha) for url,name,size,sha in downloads]
    if len(set(p for p,*_ in pairs))!=len(pairs):raise ValueError('Duplicate shards')
    total=sum(sz or 0 for _,_,sz,_ in pairs)
    limit=policy.get('cache_gb',64)*10**9
    needed=sum(sz or 0 for p,_,sz,_ in pairs if not p.exists())
    old=sorted((p for p in root.rglob('*.gguf') if local not in p.parents and not p.is_symlink()),key=lambda p:p.stat().st_mtime)
    used=sum(p.stat().st_size for p in old)
    for p in old:
        if used+total<=limit:break
        used-=p.stat().st_size
        p.unlink()
    if needed+3*10**9>shutil.disk_usage(root).free:raise RuntimeError('Insufficient SSD space')
    t0=time.monotonic()
    last=[0.0]
    done={p:0 for p,*_ in pairs}
    initial=sum(p.with_suffix('.gguf.partial').stat().st_size for p,*_ in pairs if p.with_suffix('.gguf.partial').is_file())
    lock=threading.Lock()
    def update(p,n):
        with lock:
            done[p]=n; count=sum(done.values()); t=time.monotonic()
            if t-last[0]<2 and count!=total:return
            speed=max(0,count-initial)/max(t-t0,.001); last[0]=t
            print('KOINO_PROGRESS '+json.dumps(dict(bytes=count,total=total,percent=100*count/total if total else None,
                    MB_s=speed/1e6,eta_s=max(total-count,0)/speed if total and speed else None)),flush=True)
    cancel=threading.Event()
    def worker(item):
        p,url,sz,sha=item
        origin=drive/rel/p.name if drive else None
        stats=drive/'speeds.json' if drive else None
        rates={}
        if stats and stats.is_file():
            try:rates=json.loads(stats.read_text())
            except (ValueError,OSError):pass
        prefer=rates.get('drive',float('inf'))>=rates.get('https',0)
        try:
            method,elapsed=fetch(url,p,sz,sha,request,update,lambda:cancel.is_set() or (root.parent/'cancel').exists(),origin if prefer else None)
            if origin and method=='https':
                try:
                    origin.parent.mkdir(parents=True,exist_ok=True)
                    tmp=origin.with_suffix('.copying')
                    shutil.copyfile(p,tmp)
                    if valid(tmp,sz,sha):tmp.replace(origin)
                except OSError:print('Drive cache unavailable; using SSD',flush=True)
            if stats and elapsed:
                try:
                    with lock:
                        if stats.exists():rates=json.loads(stats.read_text())
                        rates[method]=p.stat().st_size/elapsed
                        stats.write_text(json.dumps(rates))
                except (OSError,ValueError):pass
            return dict(name=p.name,source=method,seconds=elapsed,bytes=p.stat().st_size,verified=bool(sha))
        except Exception:
            cancel.set()
            raise
    with ThreadPoolExecutor(max_workers=2) as pool: transfers=list(pool.map(worker,pairs))
    return local,dict(revision=revision,transfers=transfers,files=inventory(root),drive=bool(drive))
