import re,json,sys
sys.stdout.reconfigure(encoding='utf8')
exec(open('ver2.py',encoding='utf8').read())
c=json.load(open('calc2.json',encoding='utf8'));g=[k for _,n in c['groups'] for k in n];J=json.load(open('calc10.json',encoding='utf8'))['w']
lab=json.load(open('../../../../vue-frontend/src/i18n/locales/he/hebrewCalendar.json',encoding='utf8'))['zmanim']
q=lambda t:re.sub(r'[\s;⟪⟫]','',t)
W=[t for t in rows('short.docx') if 'אופן החישוב' in t[0]];r=[x for x in W[-1][1:] if len(x)==5]
print(W[0][0],[len([x for x in t if len(x)==5])-1 for t in W],'names',[x[0] for x in r]==[lab[k] for k in g],'bad',[k for k,x in zip(g,r) if q(x[3])!=q(J[k][0]) or q(x[4])!=q(J[k][1])])
print('empty',[x[0] for t in W for x in t if len(x)==5 and not all(y.strip() for y in x[:5])])
for t in rows('short.docx'):
    for x in t:
        for y in x:
            if re.search(r'\d:\d\d|בסיון|בטבת|תשפ|הדוגמה|לעיל',y): print('>',x[0],'|',y)
