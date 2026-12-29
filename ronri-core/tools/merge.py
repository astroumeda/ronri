import json,glob,sys
seen={}; units={}; checks={}; direct={}; dropped=0
for f in sorted(glob.glob(sys.argv[1]+'/rec/*.jsonl')):
    for l in open(f):
        k,a,r=json.loads(l)
        if k=='paper':
            c=json.loads(a); key=json.dumps([c['text'],c['path'].rsplit('/',1)[-1],c['files'] if c['text'] is None or '\\input' in c['text'] or 'import' in c['text'] or 'includegraphics' in c['text'] else 0],sort_keys=True)
            if key not in seen: seen[key]=(c,r)
        elif k=='check':
            c=json.loads(a); checks.setdefault(json.dumps([c['text'],c['path'].rsplit('/',1)[-1],c['files']],sort_keys=True),(c,r))
        elif k=='dropped': dropped+=1
        elif k=='direct':
            c=json.loads(a); direct.setdefault(json.dumps([c['what'],c['args'],c['path'].rsplit('/',1)[-1]],sort_keys=True),(c,r))
        else: units[k+json.dumps(a)]=[k,a,r]
print(len(seen),'papers',len(checks),'checks',len(units),'unit calls',len(direct),'direct calls',dropped,'too large')
with open(sys.argv[2]+'/papers.jsonl','w') as o:
    for c,r in seen.values(): o.write(json.dumps({**c,'want':r},ensure_ascii=False)+'\n')
with open(sys.argv[2]+'/units.jsonl','w') as o:
    for u in units.values(): o.write(json.dumps(u,ensure_ascii=False)+'\n')
with open(sys.argv[2]+'/checks.jsonl','w') as o:
    for c,r in checks.values(): o.write(json.dumps({**c,'want':r},ensure_ascii=False)+'\n')
with open(sys.argv[2]+'/direct.jsonl','w') as o:
    for c,r in direct.values(): o.write(json.dumps({**c,'want':r},ensure_ascii=False)+'\n')
