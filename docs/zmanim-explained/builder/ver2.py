import zipfile,re,json,glob,sys
sys.stdout.reconfigure(encoding='utf8')
from xml.etree import ElementTree as E
n='{http://schemas.openxmlformats.org/wordprocessingml/2006/main}'
def rows(p):
    d=E.fromstring(zipfile.ZipFile(p).read('word/document.xml'))
    return [[[''.join(t.text or '' for t in c.iter(n+'t')) for c in r.findall(n+'tc')] for r in t.findall(n+'tr')] for t in d.iter(n+'tbl')]
