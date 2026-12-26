import sqlite3,sys,re,os
sys.stdout.reconfigure(encoding='utf8')
c=sqlite3.connect('file:'+os.environ['SEFORIM_DB'].replace('\\','/')+'?mode=ro',uri=True)
from compression import zstd
D=[zstd.ZstdDict(v) for r in c.execute('select * from zstd_dict') for v in r if isinstance(v,bytes)]
def dec(t):
    if not isinstance(t,bytes): return t
    for d in D+[None]:
        try: return zstd.decompress(t,zstd_dict=d).decode('utf8')
        except zstd.ZstdError: pass
    return ''
def go(title,refs,pat,w=230,mx=6):
    bs=c.execute("select id,title from book where title like ?",(title,)).fetchall()
    for b,t in bs[:6]:
        for rf in refs:
            n=0
            for r,x in c.execute("select l.heRef,x.content from line l join line_content x on x.id=l.id where l.bookId=? and l.heRef like ?",(b,rf)):
                v=re.sub('<[^>]+>','',dec(x))
                v2=re.sub('[\u0591-\u05c7]','',v)
                for m in re.finditer(pat,v2):
                    print('%%',t,'|',r,'|',v2[max(0,m.start()-w):m.end()+w]);n+=1
                    if n>=mx: break
                if n>=mx: break


def L(b,ref=None,pat='.',w=130,mx=2,whole=False):
    q="select l.heRef,x.content from line l join line_content x on x.id=l.id where l.bookId=?"
    a=[b]
    if ref: q+=" and l.heRef like ?";a.append(ref)
    n=0
    for r,x in c.execute(q,a):
        v=re.sub('[\u0591-\u05c7]','',re.sub('<[^>]+>','',dec(x)))
        for m in re.finditer(pat,v):
            print('  %',r,'|',v[max(0,m.start()-w):m.end()+w]);n+=1;break
        if n>=mx:return
    if not n: print('  !! NONE')

for b,t in c.execute("select id,title from book where title like 'משנה תורה%קידוש החודש%'").fetchall():
    for h in ('%ו, ב','%ו, ג','%ו, ח'): L(b,h,'.',330,1)
L(382,'%, רצג, ב','.',200,1)
