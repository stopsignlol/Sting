"""Paired local-model benchmark. Python 3.10+, no pip dependencies."""
import argparse, json, random, re, time, subprocess, uuid, http.client, hashlib
from pathlib import Path
from tasks import TASKS, PUBLIC, EDGES, BMP, source, SIG

LANGS=['Rust','Sting']
def ask(cfg,messages):
    conn=http.client.HTTPConnection('127.0.0.1',cfg.port,timeout=cfg.timeout)
    try:
        body=json.dumps(dict(model=cfg.model,temperature=0,max_tokens=cfg.limit,messages=messages))
        conn.request('POST','/v1/chat/completions',body,{'Content-Type':'application/json'})
        r=conn.getresponse()
        data=r.read(2_000_000)
        if r.status!=200: raise RuntimeError(f'endpoint HTTP {r.status}: {data[:250]!r}')
        obj=json.loads(data)
        response=obj['choices'][0]['message']['content']
        if not isinstance(response,str): raise ValueError('Expected text model response')
        u=obj.get('usage') or {}
        return response,u
    finally: conn.close()

def program(lang,fn,pairs):
    if lang=='Rust':
        return fn+'\nfn main(){\n'+''.join(f'println!("{{}}",solve({x},{y}));\n' for x,y in pairs)+'}'
    return fn+'\nfn main() -> i32 {\n'+''.join(f'print_i32(solve({x},{y})); println("");\n' for x,y in pairs)+'return 0; }'

def sandbox(cfg,lang,code):
    name='agentbench-'+uuid.uuid4().hex
    cmd=['docker','run','--rm','--pull=never','--name',name,'-i','--network=none','--read-only',
         '--user=65534:65534','--cap-drop=ALL','--security-opt=no-new-privileges',
         '--tmpfs','/work:rw,exec,nosuid,size=192m,mode=1777','-w','/work','-e','HOME=/work',
         '-e','TMPDIR=/work','--pids-limit=64','--memory=768m','--cpus=1',
         '--ulimit','fsize=33554432:33554432',cfg.image,'sh','-c']
    build='rustc --edition=2021 -C overflow-checks=yes main.rs -o prog' if lang=='Rust' else 'sting main.sting -o prog'
    file='main.rs' if lang=='Rust' else 'main.sting'
    script=f"""cat > {file}
timeout -k 1 25 {build} > buildlog 2>&1 || {{ head -c 2000 buildlog; exit 101; }}
timeout -k 1 3 ./prog > output 2> errors || {{ head -c 1000 errors; exit 102; }}
head -c 4096 output
"""
    try:
        p=subprocess.run(cmd+[script],input=code.encode(),capture_output=True,timeout=40)
    except subprocess.TimeoutExpired:
        subprocess.run(['docker','rm','-f',name],capture_output=True,timeout=10)
        raise RuntimeError('Container timeout. Discard incomplete pair.')
    if p.returncode not in (0,101,102): raise RuntimeError(p.stderr[:500])
    return {0:'ran',101:'compile',102:'runtime'}[p.returncode],p.stdout.decode(errors='replace')

def judge(cfg,lang,fn,pairs,oracle):
    status,out=sandbox(cfg,lang,program(lang,fn,pairs))
    if status!='ran': return status,out
    expected=[str(oracle(x,y)) for x,y in pairs]
    got=out.split()
    if got==expected: return 'pass',''
    return 'wrong',f'Expected {expected}, received {got}'[:1000]

def cases(seed):
    rng=random.Random(seed)
    pairs=EDGES+[(rng.randrange(1440),rng.randrange(1440 if i%2 else 10)) for i in range(20)]
    return list(dict.fromkeys(p for p in pairs if p not in PUBLIC))

def total(rows,key):
    vals=[r[key] for r in rows]
    return sum(vals) if all(type(v) is int and v>=0 for v in vals) else None

def run(cfg,lang,task,rep,track,hidden):
    name,spec,oracle,ref,bug=task
    if track=='decoder':
        src=Path(__file__).with_name('fixtures').joinpath(lang+'.txt').read_text()
        mutations=BMP.copy()
        random.Random(cfg.seed+rep).shuffle(mutations)
        answers=[m[1 if lang=='Rust' else 2] for m in mutations]
        prompt=(f'Read the {lang} decoder below. Start each case independently with a valid uncompressed '
                '24-bit BM file, 78 bytes actual and declared, DIB size 40, offset 54, width 3, height 2, '
                'one plane and zero pixel data. All other fields are zero. Only change named fields. '
                'Return ONLY a JSON array of integer status values in order for these cases. '
                +json.dumps([m[0] for m in mutations])+'\n'+src)
    elif track=='read':
        pairs=hidden[:6]
        answers=[oracle(x,y) for x,y in pairs]
        prompt=f'Predict this {lang} function. Return ONLY a JSON array of integer outputs for {pairs} in order.\n'+source(ref)
    else:
        prompt=(f'Write only a complete {lang} function with signature {SIG}. No main, imports, I/O or markdown. '
                'Inputs are integers from 0 through 1439. '+spec+'\nExamples '+str([(x,y,oracle(x,y)) for x,y in PUBLIC]))
        if bug: prompt+='\nRepair this implementation.\n'+source(bug)
    msgs=[dict(role='user',content=prompt)]
    steps=[]
    start=time.monotonic()
    for _ in range(1 if track in ('read','decoder') else cfg.attempts):
        t=time.monotonic()
        ans,u=ask(cfg,msgs)
        latency=time.monotonic()-t
        text=re.sub(r'^\s*```\w*\s*\n|\n```\s*$','',ans).strip()
        if track in ('read','decoder'):
            try: got=json.loads(text)
            except ValueError: got=None
            ok=isinstance(got,list) and all(type(x) is int for x in got) and got==answers
            status,feedback=('pass' if ok else 'wrong'),''
        else:
            status,feedback=judge(cfg,lang,text,PUBLIC,oracle)
        steps.append(dict(input=u.get('prompt_tokens'),output=u.get('completion_tokens'),usage=u,
                          model_s=latency,answer=ans,status=status,feedback=feedback))
        if status=='pass':
            if track in ('write','repair'):
                status,_=judge(cfg,lang,text,hidden,oracle)
                if status!='pass': status='heldout_'+status
            break
        msgs.extend([dict(role='assistant',content=ans),dict(role='user',content=status+' '+feedback+'\nReturn only the corrected function.')])
    a,b=total(steps,'input'),total(steps,'output')
    return dict(language=lang,task=name,track=track,rep=rep,prompt=prompt,steps=steps,status=status,
                passed=status=='pass',first=status=='pass' and len(steps)==1,retries=len(steps)-1,
                seconds=time.monotonic()-start,input=a,output=b,tokens=None if None in (a,b) else a+b)

def report(rows):
    for track in sorted(set(r['track'] for r in rows)):
        grouped={}
        for r in rows:
            if r['track']==track: grouped.setdefault((r['task'],r['rep']),{})[r['language']]=r
        pairs=[g for g in grouped.values() if len(g)==2]
        print(track,'paired trials',len(pairs),'incomplete',len(grouped)-len(pairs))
        both=[g for g in pairs if all(r['passed'] for r in g.values())]
        for lang in LANGS:
            sample=[g[lang] for g in pairs]
            n=sum(r['passed'] for r in sample)
            budget=total(sample,'tokens')
            print(lang,dict(first=sum(r['first'] for r in sample),
                  passed=n,only_this_language=n-len(both),retries=total(sample,'retries'),
                  input=total(sample,'input'),output=total(sample,'output'),
                  tokens_per_success=round(budget/n,1) if n and budget is not None else None,
                  wall_s=round(sum(r['seconds'] for r in sample),2)))
        rust,sting=[total([g[l] for g in both],'tokens') for l in LANGS]
        print('joint successes',len(both),'Sting token savings %',round(100*(1-sting/rust),2) if rust and sting is not None else None)

def main():
    p=argparse.ArgumentParser()
    p.add_argument('--model')
    p.add_argument('--port',type=int,default=8080)
    p.add_argument('--track',choices=['all','read','decoder','write','repair'],default='all')
    p.add_argument('--reps',type=int,default=1)
    p.add_argument('--seed',type=int,default=70)
    p.add_argument('--attempts',type=int,default=3)
    p.add_argument('--limit',type=int,default=1024)
    p.add_argument('--timeout',type=int,default=180)
    p.add_argument('--image',default='sting-agentbench:local')
    p.add_argument('--out',type=Path,default=Path('results.jsonl'))
    p.add_argument('--report',type=Path)
    cfg=p.parse_args()
    if cfg.report:
        return report([json.loads(s) for s in cfg.report.read_text().splitlines()])
    if not cfg.model or min(cfg.reps,cfg.attempts,cfg.limit,cfg.timeout)<1: p.error('Provide --model and positive budgets')
    if cfg.out.exists(): p.error('Choose a fresh --out path')
    image_id=None
    records=[]
    tasks=[(track,t) for track in ['read','write','repair'] for t in TASKS
           if cfg.track in ('all',track) and (track=='read' or (track=='repair')==bool(t[4]))]
    if cfg.track in ('all','decoder'):
        tasks.append(('decoder',('bmp',None,None,None,None)))
    if cfg.track in ('all','write','repair'):
        image_id=subprocess.check_output(['docker','image','inspect',cfg.image,'--format','{{.Id}}'],text=True).strip()
        cfg.image=image_id
        for track,task in tasks:
            if track in ('read','decoder'): continue
            for lang in LANGS:
                status,why=judge(cfg,lang,source(task[3]),PUBLIC+cases(cfg.seed),task[2])
                if status!='pass': raise RuntimeError(f'Preflight failed {task[0]} {lang} {status} {why}')
    digest=hashlib.sha256(b''.join((Path(__file__).parent/f).read_bytes() for f in ['bench.py','tasks.py','fixtures/Rust.txt','fixtures/Sting.txt'])).hexdigest()
    with cfg.out.open('x',encoding='utf8') as log:
        for rep in range(cfg.reps):
            order=tasks.copy()
            random.Random(cfg.seed+rep//2).shuffle(order)
            for idx,(track,task) in enumerate(order):
                hidden=cases(cfg.seed+rep)
                random.Random(f'{cfg.seed}-{rep}-{task[0]}').shuffle(hidden)
                for lang in (LANGS if (idx+rep)%2==0 else LANGS[::-1]):
                    r=run(cfg,lang,task,rep,track,hidden)
                    r.update(config={**vars(cfg),'out':str(cfg.out)},suite_sha256=digest)
                    print(json.dumps(r),file=log,flush=True)
                    print(track,task[0],lang,r['status'],r['tokens'],flush=True)
                    records.append(r)
    report(records)
if __name__=='__main__': main()
