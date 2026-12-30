import unittest, io, json, tempfile, threading, sys, contextlib
from types import SimpleNamespace
from unittest.mock import patch
from http.server import BaseHTTPRequestHandler,HTTPServer
from pathlib import Path
import bench as b

cfg=SimpleNamespace(attempts=3)
class Tests(unittest.TestCase):
    def test_retry(self):
        def model(config,msg):
            return 'fn',dict(prompt_tokens=len(msg)*10,completion_tokens=2,prompt_tokens_details={'cached_tokens':4})
        with patch.object(b,'ask',model),patch.object(b,'judge',side_effect=[('compile','oops'),('pass',''),('pass','')]):
            r=b.run(cfg,'Rust',b.TASKS[0],0,'repair',[(1,1)])
            self.assertEqual((r['passed'],r['first'],r['tokens'],r['retries']),(True,False,44,1))
    def test_heldout(self):
        with patch.object(b,'ask',return_value=('fn',{})),patch.object(b,'judge',side_effect=[('pass',''),('wrong','secret')]):
            r=b.run(cfg,'Sting',b.TASKS[0],0,'repair',[(1,1)])
            self.assertEqual(r['status'],'heldout_wrong')
            self.assertIsNone(r['tokens'])
            self.assertNotIn('secret',str(r))
    def test_report(self):
        rows=[dict(language=l,track='write',task=t,rep=0,passed=t==1,first=t==1,retries=0,input=10,output=5,tokens=15,seconds=1)
              for l in b.LANGS for t in [1,2]]
        with contextlib.redirect_stdout(io.StringIO()) as out: b.report(rows+[{**rows[0],'task':3}])
        self.assertIn("tokens_per_success': 30.0",out.getvalue())
        self.assertIn('incomplete 1',out.getvalue())
    def test_endpoint(self):
        class Fake(BaseHTTPRequestHandler):
            def log_message(self,*args): pass
            def do_POST(self):
                obj=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
                assert obj['temperature']==0 and self.path=='/v1/chat/completions'
                self.send_response(200)
                self.end_headers()
                self.wfile.write(json.dumps(dict(choices=[{'message':{'content':'[]'}}],usage=dict(prompt_tokens=8,completion_tokens=3))).encode())
        with HTTPServer(('127.0.0.1',0),Fake) as h,tempfile.TemporaryDirectory() as tmp:
            thread=threading.Thread(target=h.serve_forever,daemon=True)
            thread.start()
            try:
                path=Path(tmp)/'results.jsonl'
                with patch.object(sys,'argv',['bench.py','--track','read','--out',str(path),'--model','fixture','--port',str(h.server_port)]),contextlib.redirect_stdout(io.StringIO()):
                    b.main()
                rows=list(map(json.loads,path.read_text().splitlines()))
                self.assertEqual(len(rows),16)
                self.assertTrue(all(r['tokens']==11 and not r['passed'] for r in rows))
            finally: h.shutdown()
    def test_decoder(self):
        for idx,lang in enumerate(b.LANGS,1):
            rows=b.BMP.copy()
            b.random.Random(42).shuffle(rows)
            answer=json.dumps([m[idx] for m in rows])
            with patch.object(b,'ask',return_value=(answer,{})):
                r=b.run(SimpleNamespace(seed=42),lang,('bmp',None,None,None,None),0,'decoder',[])
                self.assertTrue(r['first'])
                self.assertIn('pixel_bytes',r['prompt'])
    def test_failed_budget(self):
        with patch.object(b,'ask',return_value=('x',dict(prompt_tokens=3,completion_tokens=5))), patch.object(b,'judge',return_value=('compile','bad')):
            r=b.run(cfg,'Sting',b.TASKS[0],0,'repair',[])
            self.assertEqual((r['tokens'],r['passed'],r['retries']),(24,False,2))
    def test_cases(self):
        for seed in range(25): self.assertFalse(set(b.cases(seed)) & set(b.PUBLIC))
        for _,_,oracle,_,_ in b.TASKS:
            for a,z in b.PUBLIC+b.cases(1): self.assertIs(type(oracle(a,z)),int)
if __name__=='__main__': unittest.main()
