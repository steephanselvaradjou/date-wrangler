import sys,json,re,ast,glob,random; sys.path[:0]=['./src']
from date_wrangler.rules import RULES
names=json.load(open('./crates/date-wrangler-core/tests_patterns.json',encoding='utf8'))
P=set()
for g in glob.glob('./tests/test_*.py'):
    for n in ast.walk(ast.parse(open(g,encoding='utf8').read())):
        if isinstance(n,ast.Constant) and isinstance(n.value,str) and 3<len(n.value)<110: P.add(n.value)
P=sorted(P); r=random.Random(4); T=r.sample(P,1300)
ODD=['é','ı','İ','ſ','\u212a','²','१','\u00a0','\u2009','\u200b','ß','e\u0301','日','\x1c','\n','–','’','\u2028','Ω']
for _ in range(700):
    t=r.choice(P); 
    for _ in range(r.randint(1,2)): i=r.randint(0,len(t)); t=t[:i]+r.choice(ODD)+t[i:]
    T.append(t)
T+=[t[:r.randint(1,len(t))]+x for t in r.sample(P,300) for x in ('\n',' ')]
isp=names['kinds']; keep=[i for i,(n,k) in enumerate(isp) if k=='pattern']
pats={i:(names['texts'][i][0],re.compile(names['texts'][i][1],(re.I if 'i' in names['texts'][i][2] else 0)|(re.S if 's' in names['texts'][i][2] else 0))) for i in keep}
out=[]
for i in keep:
    p=pats[i][1]; row=[]
    for j,t in enumerate(T):
        for h,f in enumerate((p.search,p.match,p.fullmatch)):
            m=f(t)
            if m: row.append([j,h,[ [len(t[:a].encode()),len(t[:b].encode())] if a>=0 else None for a,b in m.regs]])
    out.append([pats[i][0],row])
low=[t.lower() if t.isascii() else t for t in T]
for R in RULES:
    if R.pattern is None: continue
    p=re.compile(R.pattern); row=[]
    for j,t in enumerate(low):
        m=p.search(t)
        if m: row.append([j,3,[[len(t[:a].encode()),len(t[:b].encode())] if a>=0 else None for a,b in m.regs]])
    out.append(['rule '+R.name,row])
json.dump({'texts':T,'low':low,'rows':out},open(sys.argv[1],'w',encoding='utf8'))
print(len(T),'texts',len(out),'patterns',sum(len(x[1]) for x in out),'matches')
