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
