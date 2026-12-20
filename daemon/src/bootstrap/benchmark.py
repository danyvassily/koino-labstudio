"""Local measurements against one loaded runtime. Never allocate a VM or save a prompt."""
import csv, http.client, io, json, math, os, statistics, sys, time, uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

def percentile(values, p):
    values=sorted(x for x in values if x is not None)
    if values:return values[max(0,math.ceil(p*len(values))-1)]

def one(port,key,model,task,context,timeout,engine='llama.cpp'):
    begin=time.monotonic()
    conn=http.client.HTTPConnection('127.0.0.1',port,timeout=timeout)
    token=uuid.uuid4().hex[:6]
    data=dict(model=model,temperature=0,stream=True,max_tokens=96,
              stream_options={'include_usage':True},messages=[{'role':'user','content':'Return only the word BLUE.'}])
    if context:
        data['messages'][0]['content']=' background' * max(1,context-192)+'\nReturn only the word BLUE.'
    if task=='json':
        data['messages'][0]['content']='Return exactly one JSON object with property answer equal to integer 42.'
        data['response_format']={'type':'json_object'}
    if task=='tool':
        data['messages'][0]['content']='Call the echo_probe tool with value '+token
        data['tools']=[dict(type='function',function=dict(name='echo_probe',parameters=dict(type='object',properties={'value':{'type':'string'}},required=['value'])))]
    result=dict(task=task,target=context,ok=False,ttft_ms=None,visible_ms=None,completion=None,prompt=None,
                prompt_tps=None,tps=None,cached=None,reasoning=None,acceptance=None,error=None)
    try:
        conn.request('POST','/v1/chat/completions',json.dumps(data),{'Content-Type':'application/json','Authorization':'Bearer '+key})
        response=conn.getresponse()
        if response.status!=200:raise ValueError('HTTP '+str(response.status))
        out=[];name='';args='';done=False
        for line in response:
            if time.monotonic()-begin>timeout:raise TimeoutError()
            if not line.startswith(b'data:'): continue
            raw=line[5:].strip()
            if raw==b'[DONE]':
                done=True
                break
            event=json.loads(raw)
            for x in event.get('choices') or []:
                delta=x.get('delta') or {}
                elapsed=round((time.monotonic()-begin)*1000,2)
                if delta.get('content') or delta.get('reasoning_content') or delta.get('reasoning') or delta.get('tool_calls'):
                    if result['ttft_ms'] is None:result['ttft_ms']=elapsed
                if delta.get('content'):
                    if result['visible_ms'] is None:result['visible_ms']=elapsed
                    out.append(delta['content'])
                for call in delta.get('tool_calls') or []:
                    f=call.get('function',{})
                    name+=f.get('name') or ''
                    args+=f.get('arguments') or ''
            u=event.get('usage') or {}
            t=event.get('timings') or {}
            for k,v in dict(prompt=u.get('prompt_tokens',t.get('prompt_n')),completion=u.get('completion_tokens',t.get('predicted_n')),
                            cached=(u.get('prompt_tokens_details') or {}).get('cached_tokens',t.get('cache_n')),
                            reasoning=(u.get('completion_tokens_details') or {}).get('reasoning_tokens'),
                            tps=t.get('predicted_per_second'),prompt_tps=t.get('prompt_per_second')).items():
                if v is not None:result[k]=v
            if t.get('draft_n'):result['acceptance']=t.get('draft_n_accepted',0)/t['draft_n']
        if not done:raise ConnectionError('Incomplete stream')
        text=''.join(out).strip()
        if task=='json':ok=json.loads(text)=={'answer':42}
        elif task=='tool':ok=(name=='echo_probe' and json.loads(args)=={'value':token})
        else:ok=text.strip('.').upper()=='BLUE'
        result['ok']=ok
    except Exception as e:
        result['error']=str(e) if str(e).startswith('HTTP ') else type(e).__name__
    finally:
        conn.close()
        result['total_ms']=round((time.monotonic()-begin)*1000,2)
    return result

def bench(d,config):
    hw=config['hardware'] or {}
    path=d/'benchmarks.jsonl'
    key=(d/'gateway.key').read_text().strip()
    model=config['model']
    rows=[]
    kind=config['engine']
    deadline=time.monotonic()+config['seconds']
    def measured(task,ctx,n):
        if time.monotonic()+1>=deadline or (d/'cancel-bench').exists():return None
        row=one(config['port'],key,model,task,ctx,min(300,max(1,int(deadline-time.monotonic()))),kind)
        live=hw.get("live") or hw.get("after",{})
        try:
            sample=json.loads((d/"sample.json").read_text())
            if abs(time.time()-sample["sample_at"])<60 and sample["gpu"]==live.get("gpu"):live=sample
        except (OSError,ValueError,TypeError,KeyError):pass
        rate=config.get("rate")
        row.update(estimated_cu=rate*row["total_ms"]/3600000/n if rate else None,rate=rate,
                   gpu_sample_at=live.get("sample_at"),peak_used_mib=live.get("peak_used_mib"),
                   gpu_utilization=live.get("utilization"),free_ram_mib=live.get("free_ram_mib"),
                   at=int(time.time()),model=model,engine=kind,concurrency=n,
                   gpu=hw.get('after',{}).get('gpu'),quant=hw.get('model',{}).get('quantization'),
                   revision=hw.get('cache',{}).get('revision'),profile=config['profile'],
                   settings=hw.get('plan',{}),cold_s=hw.get('cold_s'),load_s=hw.get('load_s'),
                   sample='first' if not rows else 'warm',series=config['id'])
        return row
    with path.open('a') as f:
        for ctx in config['contexts']:
            for n in config['clients']:
                with ThreadPoolExecutor(n) as pool:
                    for _ in range(config['repeats']):
                        for task in (['text','json','tool'] if ctx==0 else ['text']):
                            if time.monotonic()>=deadline or (d/'cancel-bench').exists():return
                            for row in pool.map(lambda _:measured(task,ctx,n),range(n)):
                                if row:
                                    rows.append(row)
                                    f.write(json.dumps(row,ensure_ascii=False,allow_nan=False)+'\n')
                                    f.flush()
    print(json.dumps({'samples':len(rows),'p50_ms':percentile([r['total_ms'] for r in rows],.5),
                      'p95_ms':percentile([r['total_ms'] for r in rows],.95)}))
if __name__=='__main__':
    os.umask(0o077)
    bench(Path(sys.argv[1]),json.load(sys.stdin))
