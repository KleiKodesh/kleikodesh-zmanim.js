import sqlite3,sys,re,os
from compression import zstd
sys.stdout.reconfigure(encoding='utf8')
c=sqlite3.connect('file:'+os.environ['LIBRARY_DB'].replace('\\','/')+'?mode=ro',uri=True)
D=[zstd.ZstdDict(v) for r in c.execute('select * from zstd_dict') for v in r if isinstance(v,bytes)]
def dec(t):
    if not isinstance(t,bytes): return t
    for d in D+[None]:
        try: return zstd.decompress(t,zstd_dict=d).decode('utf8')
        except zstd.ZstdError: pass
    return ''
cl=lambda x:re.sub(r'\s+',' ',re.sub('[\u0591-\u05bd\u05bf-\u05c7]','',re.sub('<[^>]+>','',dec(x) or ''))).strip()
def scan(b,pat,w=300,mx=12,ref=None):
    n=0
    for r,i,x in c.execute('select heRef,lineIndex,content from line where bookId=?'+(' and heRef like ?' if ref else '')+' order by lineIndex',(b,ref) if ref else (b,)):
        v=cl(x)
        for m in re.finditer(pat,v):
            print('@@',r,i,'|',v[max(0,m.start()-w):m.end()+w]);n+=1
            break
        if n>=mx:break
    if not n:print('none',b,pat)
