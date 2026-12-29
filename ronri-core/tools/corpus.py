import sys,os,json
from concurrent.futures import ProcessPoolExecutor
def one(p):
    import dump
    from ronri.parser import parse
    try: return json.dumps({"path":p,"text":None,"files":None,"want":dump.paper(parse(p))},ensure_ascii=False)
    except UnicodeDecodeError: return None
if __name__=='__main__':
    root='/usr/local/texlive/2020/texmf-dist/doc/latex'
    fs=[os.path.join(a,f) for a,_,x in os.walk(root) for f in x if f.endswith('.tex') and 6000<os.path.getsize(os.path.join(a,f))<250000]
    fs=[f for f in fs if b'\\begin{document}' in open(f,'rb').read()]
    fs=sorted(fs)[::max(1,len(fs)//700)]
    with ProcessPoolExecutor(5) as ex, open(sys.argv[1],'w') as o:
        n=0
        for r in ex.map(one,fs,chunksize=8):
            if r: o.write(r+'\n'); n+=1
    print(n,'of',len(fs),'corpus docs')
