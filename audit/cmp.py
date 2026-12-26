import json,collections
def load(t):
    d=json.load(open(f'/tmp/sc/res/capture-{t}.json'))
    agg=collections.defaultdict(float); cnt=collections.Counter()
    for x in d['timings']:
        k=(x['kind'],x['label']); agg[k]+=x['ms']; cnt[k]+=1
    return d,agg,cnt
dv,av,cv=load('v198'); di,ai,ci=load('i20'); dp,ap,cp=load('p817')
common=set(av)&set(ai); new=set(ai)-set(av); gone=set(av)-set(ai)
print('common',len(common),'v198 sum',round(sum(av[k] for k in common)),'i20 sum',round(sum(ai[k] for k in common)))
print('new',len(new),'sum',round(sum(ai[k] for k in new)),' gone',len(gone),round(sum(av[k] for k in gone)))
print('\nTop growth in common labels (sum over sets, ms):')
for k in sorted(common,key=lambda k:ai[k]-av[k],reverse=True)[:25]:
    print(f'  {k[0]:7} {k[1][:60]:60} {av[k]:8.0f} -> {ai[k]:8.0f}  n {cv[k]}->{ci[k]}')
print('\nTop new labels:')
for k in sorted(new,key=lambda k:-ai[k])[:30]:
    print(f'  {k[0]:7} {k[1][:60]:60} {ai[k]:8.0f} n {ci[k]}')
print('\ngone:',[k[1] for k in gone][:30])
print('\np817 vs i20 top diffs:')
for k in sorted(set(ap)|set(ai),key=lambda k:-abs(ap.get(k,0)-ai.get(k,0)))[:10]:
    print(f'  {k[1][:60]:60} {ai.get(k,0):8.0f} -> {ap.get(k,0):8.0f}')
print('\nSame-count common labels: ratio of sums')
same=[k for k in common if cv[k]==ci[k]]
sv=sum(av[k] for k in same); si=sum(ai[k] for k in same)
print(len(same), round(sv), round(si), round(si/sv,3))
dbl=[k for k in common if cv[k]!=ci[k]]
print('count-changed', len(dbl), round(sum(av[k] for k in dbl)), round(sum(ai[k] for k in dbl)), 'per-instance', round(sum(av[k] for k in dbl)/sum(cv[k] for k in dbl),1), round(sum(ai[k] for k in dbl)/sum(ci[k] for k in dbl),1))
# source sizes by label
def srcs(d):
    out={}
    for x in d['timings']:
        if x['kind']=='module':
            out.setdefault(x['label'],[]).append(len(d['sources'][x['source']]['code']))
    return out
sv_,si_=srcs(dv),srcs(di)
print('\nModule source sizes (max over sets), v198 -> i20:')
for k in sorted(set(sv_)|set(si_), key=lambda k:-max(si_.get(k,[0]))):
    a=max(sv_.get(k,[0])); b=max(si_.get(k,[0]))
    print(f'  {k[:55]:55} {a:8} -> {b:8}  {"" if not a else f"{b/a:.2f}x"}')
