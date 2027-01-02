import sys,random,json; sys.path.insert(0,'./src')
from datetime import date,timedelta
from date_wrangler import calendars as c, arith as a
from date_wrangler.config import FiscalCalendar,YearLabel
from date_wrangler.types import *
r=random.Random(7); out=[]
def show(x):
    if isinstance(x,DateRange): return f"{x.start}|{x.end}|{x.grain.value}|{x.basis.value}|{x.mod.value if x.mod else None}|{x.anchor.value}|{int(x.counted_in_period)}"
    if isinstance(x,list): return ' ; '.join(map(show,x))
    if isinstance(x,bool): return str(int(x))
    return str(x)
def q(op,args,f):
    try: v=show(f())
    except Exception as e: v='ERR '+str(e)
    out.append([op,args,v])
def day():
    k=r.random()
    if k<.12: return r.choice([date(1,1,1),date(1,1,9),date(9999,12,31),date(9999,12,1),date(9998,12,31),date(2,1,1)])
    if k<.3: return date(r.choice([2000,1900,2024,2023,2100]),2,28)+timedelta(r.randint(-1,2))
    return date(1990,1,1)+timedelta(r.randint(0,20000))
for _ in range(9000):
    d=day(); n=r.choice([0,1,-1,3,-3,12,-12,r.randint(-300,300),r.randint(-120000,120000)])
    q('add_months',[str(d),n],lambda:a.add_months(d,n))
    q('weekday',[str(d)],lambda:d.weekday()); q('plus',[str(d),n],lambda:(d+timedelta(n)) if True else 0) if date(20,1,1)<d<date(9000,1,1) and abs(n)<400 else None
    we=r.choice([[5,6],[4,5],[6],[]]); hs=sorted({str(d+timedelta(r.randint(-20,40))) for _ in range(r.randint(0,3))}) if 1900<d.year<3000 else []
    H={date.fromisoformat(h) for h in hs}; m=r.randint(-40,40)
    q('add_business',[str(d),m,we,hs],lambda:a.add_business_days(d,m,we,H))
    e=d+timedelta(r.randint(-5,400)) if 1900<d.year<3000 else d
    q('count_business',[str(d),str(e),we,hs],lambda:a.count_business_days(d,e,we,H))
    w=r.randint(-1,7); q('week',[str(d),w],lambda:c.week_range(d,w)); q('day',[str(d)],lambda:c.day_range(d))
for _ in range(9000):
    s=r.randint(1,12); l=r.randint(0,1); cal=FiscalCalendar(s,[YearLabel.END_YEAR,YearLabel.START_YEAR][l]); y=r.choice([2024,2025,r.randint(1900,2100),r.choice([0,1,2,9998,9999,10000])]); b=r.randint(0,1); B=[Basis.CALENDAR,Basis.FISCAL][b]; k=r.randint(0,5); mo=r.randint(0,13); wk=r.randint(0,55); d=day(); ws=r.randint(0,6)
    A=[s,l,y,b,k]
    q('year',A,lambda:c.year_range(y,cal,B)); q('half',A,lambda:c.half_range(y,k,cal,B)); q('quarter',A,lambda:c.quarter_range(y,k,cal,B))
    q('month',[y,mo],lambda:c.month_range(y,mo)); q('fmonth',[s,l,y,mo],lambda:c.fiscal_month_range(y,mo,cal)); q('fyof',[s,l,str(d)],lambda:c.fiscal_year_of(d,cal))
    if 1<=mo<=12: q('cyof',[s,l,mo,y],lambda:c.calendar_year_of(mo,y,cal))
    q('iso',[y,wk],lambda:c.iso_week_range(y,wk)); q('numbered',[y,wk,ws],lambda:c.numbered_week_range(y,wk,ws))
G=list(Grain)
def rng():
    s=day(); e=s+timedelta(r.choice([0,1,6,7,27,28,29,30,31,59,89,90,91,92,181,365,366,r.randint(0,900)])) if s.year<9990 else s
    if r.random()<.5 and s.year<9900 and s.year>5: s=s.replace(day=1); e=a.add_months(s,r.choice([1,1,3,6,12,2,24]))
    if r.random()<.1: s=None
    if r.random()<.1: e=None
    return DateRange(s,e,r.choice(G),r.choice(list(Basis)),None,r.choice(list(Anchor)),r.random()<.2)
for _ in range(9000):
    x,y=rng(),rng()
    if r.random()<.6 and x.start and y.start and y.end and x.start.year<9000: y=DateRange(x.start+timedelta(r.randint(0,40)),x.start+timedelta(r.randint(41,100)),y.grain,y.basis,None,y.anchor)
    X,Y=show(x),show(y); n=r.randint(-15,15); g=r.choice(G)
    for op,f in (('str',lambda:str(x)),('previous',x.previous),('year_earlier',x.year_earlier),('days',lambda:x.days),('empty',lambda:x.is_empty)): q(op,[X],f)
    q('shift',[X,n,g.value],lambda:x.shift(n,g)); 
    for op in ('intersection','hull','union','difference','overlaps','covers'): q(op,[X,Y],lambda:getattr(x,op)(y))
    q('clamp',[X,Y],lambda:x.clamp(y.start,y.end))
    if x.days is not None and x.days<1500: q('split',[X,g.value],lambda:x.split(g))
json.dump(out,open(sys.argv[1],'w')); print(len(out))
