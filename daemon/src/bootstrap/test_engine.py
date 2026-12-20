import struct, tempfile, unittest, sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent))
import autotune as a

def fake(root):
    def u(n):return struct.pack('<I',n)
    def q(n):return struct.pack('<Q',n)
    def s(x):return q(len(x))+x.encode()
    fields={'general.architecture':'example','example.block_count':8,'example.attention.head_count':8,
            'example.attention.head_count_kv':2,'example.context_length':8192,'example.embedding_length':1024}
    raw=b'GGUF'+u(3)+q(1)+q(len(fields))
    for k,v in fields.items(): raw+=s(k)+(u(8)+s(v) if isinstance(v,str) else u(4)+u(v))
    raw+=s('blk.0.attn_k.weight')+u(2)+q(8)+q(8)+u(0)+q(0)
    p=Path(root)/'sample.gguf';p.write_bytes(raw+b'\0'*(-len(raw)%32+256));return p

class Engine(unittest.TestCase):
    def test_metadata_and_vram(self):
        with tempfile.TemporaryDirectory() as d:
            f=fake(d); meta=a.inspect([f])
            self.assertEqual(meta['parameters'],64)
            self.assertEqual(meta['kv_elements'],4096)
            _,p=a.plan(meta,{'gpu':'fixture','free_mib':15000},2048,False,{'slots':2},'')
            self.assertEqual(p['estimated_mib']['kv'],32)
            with self.assertRaises(MemoryError):a.plan(meta,{'gpu':'fixture','free_mib':500},8192,True,{},'')
            with self.assertRaises(ValueError):a.plan(meta,{},16384,False,{},'')
            f.write_bytes(f.read_bytes()[:24])
            with self.assertRaises(ValueError):a.gguf(f)
    def test_no_gpu(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as d,patch.object(a.sp,'check_output',side_effect=FileNotFoundError):
            self.assertIsNone(a.hardware(d)['gpu'])

class Features(unittest.TestCase):
    def test_feature_gates(self):
        flags='--load-mode --lazy-mode --override-tensor --reasoning --chat-template-kwargs --spec-type ngram-simple'
        self.assertEqual(a.features({},flags,{})[0],[])
        m=dict(engram_names=['per_layer_token_embd.weight'],thinking=True,effort=['low'])
        args,info=a.features(m,flags,dict(thinking='LOW',speculative=True))
        self.assertIn('per_layer_token_embd=CPU',args)
        self.assertIn('ngram-simple',args)
        with self.assertRaises(ValueError): a.features(m,flags,dict(thinking='HIGH'))
        self.assertNotIn('--spec-type',a.features(m,flags,dict(speculative=True),'slower')[0])
        self.assertNotIn('-ot',a.features(m,'--lazy-mode',{})[0])

class Cache(unittest.TestCase):
    def test_resume_and_verify(self):
        import smart_cache as c, io, hashlib
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'q.gguf';p.with_suffix('.gguf.partial').write_bytes(b'123')
            part=io.BytesIO(b'456');part.status=206;part.headers={'Content-Range':'bytes 3-5/6'}
            with patch.object(c.urllib.request,'urlopen',return_value=part) as get:
                c.fetch('https://example.org/a',p,6,hashlib.sha256(b'123456').hexdigest(),c.urllib.request.Request,lambda *x:None,lambda:False)
                self.assertEqual(get.call_args.args[0].get_header('Range'),'bytes=3-')
                self.assertEqual(p.read_bytes(),b'123456')
            with self.assertRaises(InterruptedError):
                c.fetch('https://example.org/a',p,7,None,c.urllib.request.Request,lambda *x:None,lambda:True)

class Robustness(unittest.TestCase):
    def test_sweep_memory_and_native_limit(self):
        with tempfile.TemporaryDirectory() as d:
            meta=a.inspect([fake(d)])
            hw=dict(gpu='simulated',free_mib=16000,free_ram_mib=32000)
            for slots in (1,2,4,8):
                args,plan=a.plan(meta,hw,2048,False,dict(slots=slots),'--cont-batching')
                self.assertEqual(int(args[args.index('-c')+1]),2048*slots)
                self.assertEqual('--cont-batching' in args,slots>1)
            with self.assertRaises(ValueError):a.plan(meta,hw,16384,False,{},'')

    def test_interrupted_stream_is_not_a_success(self):
        import benchmark
        from unittest.mock import patch
        class Incomplete(list):
            status=200
        with patch.object(benchmark.http.client,'HTTPConnection') as client:
            client.return_value.getresponse.return_value=Incomplete([b'data: {"choices":[{"delta":{"content":"BLUE"}}]}\n'])
            result=benchmark.one(18080,'test','test','text',0,1)
            self.assertFalse(result['ok'])
            self.assertIsNone(result['completion'])
            client.return_value.request.assert_called_once()

    def test_drive_unavailable_and_bad_hash(self):
        import smart_cache as c, io, hashlib
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as d:
            key='a'*40
            link='https://huggingface.co/example/model/resolve/'+key+'/sample.gguf'
            manifest=[(link,'sample.gguf',4,hashlib.sha256(b'GGUF').hexdigest())]
            blob=io.BytesIO(b'GGUF')
            blob.status=200
            with patch.dict(c.os.environ,KOINO_DRIVE_CACHE='1'),patch.object(c.urllib.request,'urlopen',return_value=blob),patch.object(c.shutil,'disk_usage',return_value=c.shutil.disk_usage(d)._replace(free=10**11)):
                dest,report=c.stage(Path(d),'example/model',manifest,{},c.urllib.request.Request)
                self.assertEqual(report['transfers'][0]['source'],'https')
                self.assertFalse(c.valid(dest/'sample.gguf',4,'b'*64))

    def test_missing_shard_is_not_loaded(self):
        import koino_colab_server as server,io,json
        from unittest.mock import patch
        manifest={'sha':'a'*40,'siblings':[{'rfilename':'x-00001-of-00003.gguf'},{'rfilename':'x-00003-of-00003.gguf'}]}
        with patch.object(server.urllib.request,'urlopen',return_value=io.BytesIO(json.dumps(manifest).encode())):
            with self.assertRaisesRegex(RuntimeError,'Incomplete'):
                server.resolve_hf_downloads('org/repo','auto')

    def test_low_latency_kv_batch_and_ngl_tuning(self):
        with tempfile.TemporaryDirectory() as d:
            meta=a.inspect([fake(d)])
            flags='--flash-attn --batch-size --ubatch-size --n-gpu-layers --cache-reuse --slot-prompt-similarity --cache-ram'
            args_t4,plan_t4=a.plan(meta,dict(gpu='Tesla T4',free_mib=15000,free_ram_mib=12000),8192,False,dict(profile='AUTO',slots=1),flags)
            self.assertEqual(plan_t4['kv'],'q8_0')
            self.assertEqual(plan_t4['flash'],'on')
            self.assertEqual(plan_t4['batch'],2048)
            self.assertEqual(plan_t4['ubatch'],1024)
            self.assertTrue(plan_t4['full_gpu'])
            self.assertIn('-ngl',args_t4)
            self.assertIn('999',args_t4)

            args_l4,plan_l4=a.plan(meta,dict(gpu='NVIDIA L4',free_mib=23000,free_ram_mib=24000),4096,False,dict(profile='FAST',slots=1),flags)
            self.assertEqual(plan_l4['kv'],'q8_0')
            self.assertEqual(plan_l4['ubatch'],2048)
            self.assertIn('-fa',args_l4)

    def test_cache_reuse_extends_to_moe_and_skips_hybrid(self):
        flags='--cache-reuse --slot-prompt-similarity --cache-ram'
        args_dense,_=a.features(dict(kind='dense'),flags,{})
        args_moe,_=a.features(dict(kind='MoE'),flags,{})
        args_hybrid,_=a.features(dict(kind='hybrid dense'),flags,{})
        self.assertIn('--cache-reuse',args_dense)
        self.assertIn('--cache-reuse',args_moe)
        self.assertNotIn('--cache-reuse',args_hybrid)
        self.assertIn('--slot-prompt-similarity',args_dense)
        self.assertIn('0.5',args_dense)
        self.assertIn('1024',args_dense)

    def test_gemma4_swa_kv_and_safe_attention(self):
        with tempfile.TemporaryDirectory() as d:
            def u(n):return struct.pack('<I',n)
            def q(n):return struct.pack('<Q',n)
            def s(x):return q(len(x))+x.encode()
            def arr(typ, vals, fmt):
                return u(9)+u(typ)+q(len(vals))+b''.join(struct.pack('<'+fmt, v) for v in vals)
            layers=48
            pattern=[False if (i+1)%6==0 else True for i in range(layers)]
            kv_heads=[1 if (i+1)%6==0 else 8 for i in range(layers)]
            fields=[
                ('general.architecture', u(8)+s('gemma4')),
                ('gemma4.block_count', u(4)+u(layers)),
                ('gemma4.attention.head_count', u(4)+u(16)),
                ('gemma4.attention.head_count_kv', arr(4, kv_heads, 'I')),
                ('gemma4.attention.key_length', u(4)+u(512)),
                ('gemma4.attention.value_length', u(4)+u(512)),
                ('gemma4.attention.key_length_swa', u(4)+u(256)),
                ('gemma4.attention.value_length_swa', u(4)+u(256)),
                ('gemma4.attention.sliding_window', u(4)+u(1024)),
                ('gemma4.attention.sliding_window_pattern', arr(7, pattern, '?')),
                ('gemma4.context_length', u(4)+u(262144)),
                ('gemma4.embedding_length', u(4)+u(3840)),
            ]
            raw=b'GGUF'+u(3)+q(1)+q(len(fields))
            for k,v in fields: raw+=s(k)+v
            raw+=s('blk.0.attn_k.weight')+u(2)+q(8)+q(8)+u(0)+q(0)
            p=Path(d)/'gemma-4-12b-it-UD-Q4_K_XL.gguf'
            p.write_bytes(raw+b'\0'*(-len(raw)%32+256))
            meta=a.inspect([p])
            self.assertTrue(meta['has_swa'])
            self.assertEqual(meta['swa_window'],1024)
            # Simulate real 7.0 GiB weights on T4 15 GiB free VRAM at 32k ctx with mmproj
            meta['weights_mib']=7010.0
            flags='--flash-attn --batch-size --ubatch-size --n-gpu-layers --cache-reuse --slot-prompt-similarity --cache-ram --mmproj'
            hw=dict(gpu='Tesla T4',free_mib=15095,free_ram_mib=49000)
            args,plan=a.plan(meta,hw,32768,False,dict(profile='AUTO',slots=1,has_mmproj=True),flags)
            self.assertEqual(plan['kv'],'f16')
            self.assertEqual(plan['flash'],'auto')
            self.assertLess(plan['estimated_mib']['kv'],2000)
            self.assertEqual(plan['estimated_mib']['vision'],512)
            self.assertNotIn('-ctk',args)
            self.assertNotIn('-ctv',args)
            fargs,_=a.features(meta,flags,dict(profile='AUTO',slots=1))
            self.assertNotIn('--cache-reuse',fargs)
