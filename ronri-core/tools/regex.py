import re,json,sys,random,glob
got={}; comp=re._compile
def spy(p,f):
    fr=sys._getframe(1)
    while fr and fr.f_code.co_filename.endswith(('/re/__init__.py', '/re.py')): fr=fr.f_back
    if isinstance(p,str) and fr and '/ronri/ronri/' in fr.f_code.co_filename: got[p,int(f)]=1
    return comp(p,f)
re._compile=spy
import ronri.studio, ronri.parser, ronri.check, ronri.mcp
from ronri.parser import parse; from ronri.check import check
papers=[json.loads(l) for l in open(sys.argv[1])]
random.seed(4)
for c in random.sample(papers,250):
    if c['text']:
        try: check(parse('/nowhere/'+c['path'].rsplit('/',1)[-1],c['text']))
        except Exception: pass
re._compile=comp
# module-level patterns were compiled before the spy saw them in part; take them from the modules
for m in list(sys.modules.values()):
    if getattr(m,'__name__','').startswith('ronri'):
        for v in vars(m).values():
            if isinstance(v,re.Pattern) and isinstance(v.pattern,str): got[v.pattern,v.flags&~32]=1
texts=[c['text'] for c in papers if c['text']]; random.shuffle(texts)
lines=[l for t in texts[:80] for l in t.split('\n') if l.strip()]
small=random.sample(lines,60)+['Time (ms)','5[m/s] > 3','a, b ->[A1] C1 when x > 2','18 of 24 (75\\%)','３５％ 仮定：あ','','\n','x\n','\\frac{a}{b}_i^2','C1 <=> C2','((a) b) c','"q" \'r\'','f(x=1, y==2)','Straße ΔT ſ K','e.g. This. Fig. 3 is al. Fine. So "It" is.']
big=[t for t in texts if 800<len(t)<4000][:12]
out=0
with open(sys.argv[2],'w') as o:
    o.write(json.dumps({'texts':small+big},ensure_ascii=False)+'\n')
    for (p,f) in got:
        try: r=re.compile(p,f)
        except re.error: continue
        res=[[ [list(m.span(g)) for g in range(r.groups+1)] for m in r.finditer(t)] for t in small+big]
        ma=[ (m.end() if (m:=r.match(t)) else -1) for t in small+big]
        fu=[ (1 if r.fullmatch(t) else 0) for t in small]
        o.write(json.dumps([p,('i' if f&2 else '')+('m' if f&8 else '')+('s' if f&16 else ''),res,ma,fu],ensure_ascii=False)+'\n'); out+=1
print(out,'patterns')
