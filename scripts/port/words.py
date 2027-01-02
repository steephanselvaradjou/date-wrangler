import sys,json,random,ast,glob,re,unicodedata as u; sys.path.insert(0,'./src')
from date_wrangler.normalize import normalize; from date_wrangler import vocab as v
r=random.Random(9); P=set()
for g in glob.glob('./tests/test_*.py'):
    for n in ast.walk(ast.parse(open(g,encoding='utf8').read())):
        if isinstance(n,ast.Constant) and isinstance(n.value,str) and 0<len(n.value)<120: P.add(n.value)
P=sorted(P); T=list(P); D=[chr(i) for i in range(128,0x20000) if u.normalize('NFKC',chr(i))!=chr(i) and any(ord(c)<128 for c in u.normalize('NFKC',chr(i)))]+list('–—’‘ \u200b\ufeff\u00a0\u202fé日१٣')
for _ in range(9000):
    t=r.choice(P)
    for _ in range(r.randint(1,3)): i=r.randint(0,len(t)); t=t[:i]+r.choice(D)+t[i:]
    T.append(t)
for _ in range(3000):
    T.append(' '.join(r.choice(['3months','week 3-week 5','12-month','5days','Sept. 2013','Mar.-Apr. 2024','no. 3-weeks','2half','FEB.2018','15 of Mar. to 20','2wks','week no. 4-months','é 3mos','10-day–']) for _ in range(r.randint(1,4))))
out=[]
for t in T:
    n=normalize(t); b=lambda i:len(t[:i].encode())
    s=n.text+''.join('|%d,%d'%tuple(map(b,n.to_original(i,i+1))) for i in range(len(n.text)))
    L=len(n.text); s+='#%d,%d'%tuple(map(b,n.to_original(L//3,L*2//3))); out.append(['normalize',[t],s])
W=[*v.CARDINALS,*v.ORDINALS,*v._TEENS,*v._TENS,'hundred','and','couple of','a couple of','3','03','१५','3rd','4th','11th','x','-','99999','²','31st']
Q=set(W)|{r.choice([' ','-','  ','']).join(r.choice(W) for _ in range(r.randint(1,4))) for _ in range(9000)}|set(r.sample(P,2500))
for w in sorted(Q):
    for op,f in (('word',v.word_to_int),('ordinal',v.ordinal_to_int),('month_in',v.find_month)):
        try: x=str(f(w))
        except ValueError: continue  # Python fails on a bare superscript, which never gets there
        out.append([op,[w],x])
json.dump(out,open(sys.argv[1],'w')); print(len(out))
