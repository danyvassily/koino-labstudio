"""Read the actual GGUF headers and the assigned machine. All memory units are MiB."""
import json, os, re, shutil, struct, time, subprocess as sp
from math import prod
from pathlib import Path
MIB = 1024**2

def hardware(base):
    data = {"gpu": None, "free_disk_mib":shutil.disk_usage(base).free//MIB}
    if Path('/proc/meminfo').exists():
        mem = {s.split(':')[0]: int(s.split()[1])//1024 for s in Path('/proc/meminfo').read_text().splitlines() if 'kB' in s}
        data.update(ram_mib=mem['MemTotal'],free_ram_mib=mem['MemAvailable'])
    try:
        cols = "name,compute_cap,driver_version,memory.total,memory.free,utilization.gpu,temperature.gpu"
        row = sp.check_output(['nvidia-smi','--query-gpu='+cols,'--format=csv,noheader,nounits'],text=True,timeout=8).splitlines()[0]
        gpu,arch,driver,total,free,util,temp = map(str.strip,row.split(','))
        data.update(gpu=gpu,compute_capability=arch,driver=driver,total_mib=int(total),free_mib=int(free),
                    utilization=int(util) if util.isdigit() else None,temperature=int(temp) if temp.isdigit() else None)
        out=sp.check_output(['nvidia-smi'],text=True,timeout=8)
        m=re.search(r'CUDA Version:\s*([\d.]+)',out)
        if m: data['cuda_driver_max']=m[1]
        if shutil.which('nvcc'):
            m=re.search(r'release ([\d.]+)',sp.check_output(['nvcc','--version'],text=True,timeout=6))
            if m: data['cuda_toolkit']=m[1]
    except (OSError,ValueError,sp.SubprocessError,IndexError):
        pass
    return data

def gguf(path):
    size=path.stat().st_size
    with path.open('rb') as f:
        def take(n):
            if n>64*MIB or n<0 or f.tell()+n>size: raise ValueError("Invalid GGUF field length")
            b=f.read(n)
            if len(b)!=n: raise ValueError("Short GGUF field")
            return b
        def num(t): return struct.unpack('<'+t,take(struct.calcsize('<'+t)))[0]
        def string(keep=True):
            n=num('Q')
            if not keep:
                if n>size-f.tell():raise ValueError("Truncated GGUF string")
                f.seek(n,1)
                return
            return take(n).decode(errors='replace')
        formats={0:'B',1:'b',2:'H',3:'h',4:'I',5:'i',6:'f',7:'?',10:'Q',11:'q',12:'d'}
        def field(t,keep,depth=0):
            if t==8:return string(keep)
            if t in formats:return num(formats[t])
            if t!=9 or depth>1:raise ValueError("Invalid GGUF metadata")
            typ,n=num('I'),num('Q')
            if n>16000000: raise ValueError("Oversized GGUF array")
            if typ in formats and (not keep or n>4096):
                f.seek(n*struct.calcsize('<'+formats[typ]),1)
                return
            if keep and n<=4096:return [field(typ,True,depth+1) for _ in range(n)]
            for _ in range(n):field(typ,False,depth+1)
        if take(4)!=b'GGUF' or num('I') not in (2,3):raise ValueError("GGUF v2/v3 expected")
        count,kv=num('Q'),num('Q')
        if count>2000000 or kv>100000: raise ValueError("Invalid tensor count")
        meta={}
        for _ in range(kv):
            k=string()
            keep=not k.startswith('tokenizer.') or k=='tokenizer.chat_template'
            value=field(num('I'),keep)
            if keep:meta[k]=value
        tensors=[]
        for _ in range(count):
            name=string()
            n=num('I')
            if not 1<=n<=4:raise ValueError("Invalid tensor rank")
            dims=[num('Q') for _ in range(n)]
            typ,offset=num('I'),num('Q')
            tensors.append((offset,name,prod(dims),typ))
        a=int(meta.get('general.alignment',32))
        if a<1 or a>65536:raise ValueError("Invalid alignment")
        data=(f.tell()+a-1)//a*a
        tensors.sort()
        rows=[]
        for i,(off,name,params,typ) in enumerate(tensors):
            end=tensors[i+1][0] if i+1<count else size-data
            if not off<end<=size-data:raise ValueError("Invalid tensor span")
            rows.append((name,params,typ,end-off))
        return meta,rows

def inspect(paths):
    rows=[]; meta={}
    for path in paths:
        m,ts=gguf(path)
        if meta and m.get('general.architecture',meta['general.architecture'])!=meta['general.architecture']:
            raise ValueError('Mixed GGUF architectures')
        if not meta:meta=m
        rows+=ts
    arch=meta['general.architecture']
    def get(k,default=0):return meta.get(arch+'.'+k,default)
    def maxval(v):return max(v,default=0) if isinstance(v,list) else v
    hs=maxval(get('attention.head_count'))
    layers=get('block_count')
    kv=get('attention.head_count_kv',hs)
    dim=get('embedding_length')//max(1,hs)
    key=maxval(get('attention.key_length',dim))
    val=maxval(get('attention.value_length',key))
    attn={int(m[1]) for name,*_ in rows if (m:=re.search(r'blk\.(\d+)\.attn_(k|qkv)\.',name))}
    hybrid=bool(get('ssm.state_size') or any('ssm_' in n for n,*_ in rows))
    if hybrid:
        # Gated delta blocks also contain attn_qkv and have no full attention KV.
        recurrent={int(m[1]) for name,*_ in rows if (m:=re.search(r'blk\.(\d+)\.ssm_',name))}
        attn-=recurrent
    experts=get('expert_count')
    ngrams=[(n,b) for n,_,_,b in rows if re.search(r'(^|\.)per_layer_token_embd(\.|$)',n)]
    swa_window=get('attention.sliding_window',0)
    swa_pattern=get('attention.sliding_window_pattern',None)
    key_swa=maxval(get('attention.key_length_swa',key))
    val_swa=maxval(get('attention.value_length_swa',val))
    swa_kv_elements=0
    has_swa=False
    if swa_window and isinstance(swa_pattern,list) and len(swa_pattern)==layers:
        global_kv_elements=0
        for i,is_swa in enumerate(swa_pattern):
            kv_i=kv[i] if isinstance(kv,list) and i<len(kv) else (kv if not isinstance(kv,list) else kv[-1])
            if is_swa:
                swa_kv_elements+=kv_i*(key_swa+val_swa)
            else:
                global_kv_elements+=kv_i*(key+val)
        kv_elements=global_kv_elements
        has_swa=swa_kv_elements>0
    else:
        heads=(sum(kv[i] for i in attn if i<len(kv)) if isinstance(kv,list) and attn else
               sum(kv) if isinstance(kv,list) else kv*(len(attn) if hybrid and attn else layers))
        kv_elements=heads*(key+val)
    tmpl=meta.get('tokenizer.chat_template','')
    return dict(architecture=arch,layers=layers,heads=hs,kv_heads=kv,key_dim=key,value_dim=val,
        parameters=sum(t[1] for t in rows),file_type=meta.get('general.file_type'),
        quantization=paths[0].name,native_ctx=get('context_length'),experts=experts,active_experts=get('expert_used_count'),
        kind=('hybrid ' if hybrid else '')+('MoE' if experts else 'dense'),embedding=get('embedding_length'),
        kv_elements=kv_elements,swa_kv_elements=swa_kv_elements,swa_window=swa_window if has_swa else 0,has_swa=has_swa,
        weights_mib=sum(t[3] for t in rows)/MIB,
        engram_mib=sum(t[1] for t in ngrams)/MIB,engram_names=[n for n,_ in ngrams][:12],
        mtp=any('.nextn.' in n or 'mtp.' in n for n,*_ in rows),thinking='enable_thinking' in tmpl,
        effort=[e for e in ('low','medium','high') if 'reasoning_effort' in tmpl and ("'"+e+"'" in tmpl or '"'+e+'"' in tmpl)])

def plan(meta,hw,ctx,tts,policy,flags):
    profile=policy.get('profile','AUTO')
    slots=policy.get('slots',1)
    if slots==0:
        room=hw.get('free_mib',0)*.85-meta['weights_mib']-2048-(2304 if tts else 0)
        cost=meta['kv_elements']*ctx*2/MIB+256
        slots=next((n for n in (8,4,2) if room>=n*cost and '--cont-batching' in flags),1)
    if slots not in (1,2,4,8):raise ValueError('Invalid slots')
    free=hw.get('free_mib',0)
    if not hw.get('gpu') and os.getenv('KOINO_REQUESTED_GPU','CPU')!='CPU':
        raise RuntimeError('No assigned CUDA GPU')
    total=ctx*slots
    if meta['native_ctx'] and ctx>meta['native_ctx'] and not (meta['architecture']=='qwen3' and ctx<=131072):
        raise ValueError('Context exceeds native limit. Reduce context or choose a compatible model.')
    reserve=max(512,free*.08);workspace=384+64*slots;compute=256+128*slots
    voice=2304 if tts else 0
    vision=512 if policy.get('has_mmproj') else 0
    kv=policy.get('kv','auto') if profile=='EXPERT' else 'auto'
    def estimate(t):
        bytes_per={'f16':2,'q8_0':34/32,'q4_0':18/32}[t]
        global_el=meta['kv_elements']*total
        swa_win=meta.get('swa_window') or 0
        swa_el=meta.get('swa_kv_elements',0)*(min(ctx,swa_win+2048)*slots if swa_win else 0)
        return (global_el+swa_el)*bytes_per/MIB
    target=free-reserve-workspace-compute-voice-vision
    large_head=(meta.get('key_dim',0)>256 or meta.get('value_dim',0)>256 or meta.get('architecture')=='gemma4')
    if kv=='auto':
        if large_head:
            options=['f16','q8_0']
        elif hw.get('gpu') and '--flash-attn' in flags:
            if profile=='QUALITY':
                options=['f16','q8_0']
            elif profile=='FAST' or (profile=='AUTO' and ctx>=8192):
                options=['q8_0','q4_0','f16']
            elif profile=='ECO':
                options=['q8_0','q4_0']
            else:
                options=['f16','q8_0','q4_0']
        else:
            options=['f16','q8_0','q4_0'] if profile!='QUALITY' else ['f16']
            if profile=='ECO':options=['q8_0','q4_0']
        kv=next((k for k in options if meta['weights_mib']+estimate(k)<=target),options[-1])
    flash=policy.get('flash','auto') if profile=='EXPERT' else 'auto'
    if not hw.get('gpu') or flash=='off' or '--flash-attn' not in flags:
        kv='f16';flash='off'
    elif large_head and kv=='f16' and profile!='EXPERT':
        flash='auto'
    elif kv!='f16' or profile=='FAST' or ctx>=8192:flash='on'
    args=['-np',str(slots),'-c',str(total)]
    if '--flash-attn' in flags:args+=['-fa',flash]
    if kv!='f16':args+=['-ctk',kv,'-ctv',kv]
    if '--cont-batching' in flags and slots>1:args+=['--cont-batching']
    batch=None;ubatch=None
    if hw.get('gpu') and '--batch-size' in flags and '--ubatch-size' in flags:
        if free>=22000:
            batch,ubatch=2048,2048
        elif free>=14000:
            batch,ubatch=2048,1024
        else:
            batch,ubatch=1024,512
        args+=['-b',str(batch),'-ub',str(ubatch)]
    if ctx>meta['native_ctx']>0:args+=['--rope-scaling','yarn','--rope-scale',str((ctx+meta['native_ctx']-1)//meta['native_ctx']),'--yarn-orig-ctx',str(meta['native_ctx'])]
    gpu=max(0,min(meta['weights_mib'],target-estimate(kv)))
    cpu=meta['weights_mib']-gpu
    if hw.get('gpu') and cpu==0 and ('--n-gpu-layers' in flags or '-ngl' in flags):
        args+=['-ngl','999']
    if hw.get('gpu') and target<estimate(kv) or cpu>hw.get('free_ram_mib',float('inf'))+meta['engram_mib']:
        raise MemoryError('Insufficient memory. Reduce slots/context or choose a smaller quantization.')
    return args,dict(profile=profile,slots=slots,context_per_slot=ctx,kv=kv,flash=flash,batch=batch,ubatch=ubatch,full_gpu=(cpu==0),estimated_mib=dict(
        weights_gpu=gpu,weights_cpu=cpu,kv=estimate(kv),cuda=workspace,compute=compute,tts=voice,vision=vision,reserve=reserve))

def features(meta, flags, policy, verdict=None):
    supported = all(x in flags for x in ('--load-mode','--lazy-mode','--override-tensor'))
    capable = bool(meta.get('engram_names') and supported)
    mode = policy.get('engram','auto')
    args=[]
    if mode=='on' and not capable:
        raise ValueError('No verified per_layer_token_embd tensor or missing mmap flags')
    if capable and mode!='off':
        args+=['--load-mode','mmap','--lazy-mode','on','-ot','per_layer_token_embd=CPU']
    elif capable and mode=='off':
        args+=['--lazy-mode','off']
    choices=['AUTO']
    if '--reasoning' in flags and meta.get('thinking'):
        choices+=['OFF']
        if '--chat-template-kwargs' in flags:
            choices += [v.upper() for v in meta['effort']]
    thinking=policy.get('thinking','AUTO')
    if thinking not in choices:raise ValueError('Unsupported thinking level: '+thinking)
    if thinking=='OFF':
        args+=['--reasoning','off']
        if '--chat-template-kwargs' in flags and meta.get('effort'):
            args+=['--chat-template-kwargs',json.dumps({'reasoning_effort':'off','enable_thinking':False})]
    elif thinking!='AUTO':
        args+=['--chat-template-kwargs',json.dumps({'enable_thinking':True,'reasoning_effort':thinking.lower()})]
    spec='none'
    if policy.get('speculative') and '--spec-type' in flags and verdict!='slower':
        if meta.get('mtp') and 'draft-mtp' in flags:spec='draft-mtp'
        elif 'ngram-simple' in flags:spec='ngram-simple'
        if spec!='none':args+=['--spec-type',spec]
    if '--cache-reuse' in flags and 'hybrid' not in meta.get('kind','') and not meta.get('has_swa') and meta.get('architecture')!='gemma4': args+=['--cache-reuse','256']
    if '--slot-prompt-similarity' in flags: args+=['--slot-prompt-similarity','0.5']
    if '--cache-ram' in flags:args+=['--cache-ram','1024']
    return args,dict(engram=capable and mode!='off',supported_thinking=choices,
                     thinking=thinking,speculative=spec,draft_model_supported='--spec-draft-model' in flags)
