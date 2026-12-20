#!/usr/bin/env python3
"""Look for errors in the packed QLC+ fixture library (library/qlcplus-fixtures.pack):
broken XML, ranges that overlap, leave gaps or go past 255, modes naming unknown channels,
channel names used twice, and copy-paste names (a channel whose only range differs from
its name just by a number).

    python3 tools/check_library.py library/qlcplus-fixtures.pack
"""
import zlib, re, sys, json, collections
import xml.etree.ElementTree as ET
data = zlib.decompress(open(sys.argv[1],'rb').read())
i=0; fx=[]
while i < len(data):
    nl = data.index(b'\n', i)
    manu, model, typ, fname, n = data[i:nl].decode().split('\t')
    n=int(n); xml=data[nl+1:nl+1+n]; i=nl+1+n
    fx.append((manu,model,fname,xml))
def loc(t): return t.split('}')[-1]
issues=collections.defaultdict(list)  # kind -> list
per_fixture=collections.Counter()
digits=re.compile(r'\d+')
for manu,model,fname,xml in fx:
    try: root=ET.fromstring(xml)
    except ET.ParseError as e:
        issues['xml'].append((manu,model,str(e))); continue
    chans={}
    names=[]
    for ch in root:
        if loc(ch.tag)!='Channel': continue
        name=(ch.get('Name') or '').strip(); names.append(name)
        caps=[]
        for c in ch:
            if loc(c.tag)=='Capability':
                try: lo,hi=int(c.get('Min')),int(c.get('Max'))
                except: issues['cap_bad_number'].append((manu,model,name,c.get('Min'),c.get('Max'))); continue
                caps.append((lo,hi,(c.text or '').strip()))
        chans[name]=caps
        # ranges sanity
        for lo,hi,t in caps:
            if lo>hi: issues['cap_min_gt_max'].append((manu,model,name,f'{lo}-{hi} {t}'))
            if hi>255 or lo<0: issues['cap_out_of_range'].append((manu,model,name,f'{lo}-{hi} {t}'))
        s=sorted(caps)
        for (a,b,t1),(c,d,t2) in zip(s,s[1:]):
            if c<=b: issues['cap_overlap'].append((manu,model,name,f'{a}-{b} “{t1}” / {c}-{d} “{t2}”'))
            elif c>b+1: issues['cap_gap'].append((manu,model,name,f'{b+1}-{c-1} missing'))
        if s and (s[0][0]>0 or s[-1][1]<255): issues['cap_not_full'].append((manu,model,name,f'{s[0][0]}-{s[-1][1]}'))
        # single full capability whose text differs from the name only in numbers
        if len(caps)==1:
            t=caps[0][2]
            if t and t!=name and digits.sub('#',t)==digits.sub('#',name):
                issues['name_number_mismatch'].append((manu,model,name,t))
    dup=[n for n,c in collections.Counter(names).items() if c>1]
    for d in dup: issues['dup_channel_name'].append((manu,model,d,''))
    for m in root:
        if loc(m.tag)!='Mode': continue
        mname=m.get('Name'); used=[]
        for c in m:
            if loc(c.tag)=='Channel':
                cn=(c.text or '').strip(); used.append(cn)
                if cn not in chans: issues['mode_unknown_channel'].append((manu,model,mname,cn))
        if not used: issues['mode_empty'].append((manu,model,mname,''))
        nums=[int(c.get('Number')) for c in m if loc(c.tag)=='Channel' and c.get('Number','').isdigit()]
        if nums and sorted(nums)!=list(range(len(nums))): issues['mode_numbering'].append((manu,model,mname,str(sorted(nums))[:60]))
        d2=[n for n,c in collections.Counter(used).items() if c>1]
        for d in d2: issues['mode_channel_twice'].append((manu,model,mname,d))
print(len(fx),'fixtures')
for k,v in sorted(issues.items(), key=lambda x:-len(x[1])):
    fixtures=len({(a,b) for a,b,*_ in v})
    print(f'{k}: {len(v)} findings in {fixtures} fixtures')
json.dump({k:v for k,v in issues.items()}, open('/tmp/qlcscan/issues.json','w'), ensure_ascii=False, indent=0)
