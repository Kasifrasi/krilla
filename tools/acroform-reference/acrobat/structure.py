"""PDF object inspection and neutral Acrobat fixtures shared by both suites."""
import hashlib
import json
import re
from collections import defaultdict, Counter
from pypdf import PdfReader, PdfWriter
from pypdf.generic import StreamObject, DictionaryObject, ArrayObject, IndirectObject


def digest(b): return hashlib.sha256(b).hexdigest()
def dump(path, obj): path.write_text(json.dumps(obj,ensure_ascii=False),encoding="utf-8")
def read(path): return json.loads(path.read_text(encoding="utf-8"))
def ref(o):
    r=getattr(o,'indirect_reference',None)
    return f"{r.idnum} {r.generation} R" if r else "direkt"
def keys(o): return sorted(o.keys()) if isinstance(o,dict) else []
def value(x):
    if isinstance(x,ArrayObject): return [value(i.get_object()) for i in x]
    if isinstance(x,dict): return ref(x)
    return str(x)
def inspect_pdf(path):
    d=PdfReader(path,strict=False)
    root=d.trailer["/Root"]
    ac=root.get("/AcroForm")
    ac=ac.get_object() if ac else {}
    out=dict(version=d.pdf_header,override=str(root.get('/Version','')),pages=len(d.pages),form=keys(ac),widgets=[],fields=[],notes=[],co=[],orphan=[])
    notes=out["notes"]
    out["fonts"]=keys(ac["/DR"]["/Font"]) if "/DR" in ac and "/Font" in ac["/DR"] else []
    out["defaults"]={k:value(ac[k]) for k in ("/DA","/Q","/NeedAppearances","/SigFlags") if k in ac}
    out["flags"]=str(root.get("/PageMode",""))
    pages=defaultdict(list)
    objects={}
    def hidden(tree):
        for child in tree.get('/Kids',[]): yield from hidden(child.get_object())
        for page in tree.get('/Names',[])[1::2]: yield page.get_object()
    extra=list(hidden(root['/Names']['/Templates'])) if '/Names' in root and '/Templates' in root['/Names'] else []
    out['templates']=len(extra)
    for i,p in enumerate(list(d.pages)+extra,1):
        for j,r in enumerate(p.get("/Annots",[]) or []):
            o=r.get_object()
            if isinstance(o,dict) and o.get("/Subtype")=="/Widget":
                if not isinstance(r,IndirectObject): notes.append(f"Seite {i} direktes Widget [A]")
                pages[ref(o)].append([i,j,ref(p)])
                objects[ref(o)]=o
    seen=set()
    linked=set()
    terminals={}
    def widget(o,field,merged):
        key=ref(o)
        linked.add(key)
        coords=pages.get(key,[])
        if len(coords)!=1: notes.append(f"{key} in {len(coords)} Annots-Positionen [A]")
        if coords and '/P' in o and ref(o['/P'])!=coords[0][2]: notes.append(f"{key} /P widerspricht Seite [A]")
        if len(o.get('/Rect',[]))!=4: notes.append(f"{key} /Rect prüfen [A]")
        ap=o.get('/AP',{})
        ap=ap.get_object() if ap else {}
        n=ap['/N'] if '/N' in ap else None
        shape='Stream' if isinstance(n,StreamObject) else 'Zustände' if isinstance(n,dict) else 'fehlt'
        state=str(o.get('/AS',''))
        if n is None: notes.append(f"{key} kein /AP/N – Version und Ausnahmen prüfen [B]")
        if shape=='Zustände' and state not in n: notes.append(f"{key} /AS {state or 'fehlt'} ohne zugehörigen Eintrag [B]")
        w=dict(id=key,field=field,merged=merged,at=coords,rect=value(o.get('/Rect')),keys=keys(o),ap=keys(ap),normal=shape,states=keys(n) if shape=='Zustände' else [],state=state,flags=str(o.get('/F',0)),aa=keys(o['/AA']) if '/AA' in o else [],parent=ref(o['/Parent']) if '/Parent' in o else None)
        w["streams"]={}
        for label,stream in ([("N",n)] if shape=="Stream" else [(k,n[k]) for k in keys(n)] if shape=="Zustände" else []):
            if isinstance(stream,StreamObject):
                w["streams"][label]=[ref(stream),value(stream.get("/BBox")),digest(stream.get_data())]
            else: notes.append(f"{key} Zustand {label} ohne Stream [B]")
        if "/Parent" in o and not isinstance(o.raw_get("/Parent"),IndirectObject): notes.append(f"{key} direktes Parent [C]")
        out['widgets'].append(w)
        return w
    def walk(r,parent,prefix,inherit):
        o=r.get_object()
        key=ref(o)
        if not isinstance(r,IndirectObject): notes.append(f"{key} direkter Feldeintrag [C]")
        if key in seen:
            notes.append(f"{key} mehrfach im Feldbaum [C]")
            return
        seen.add(key)
        actual=ref(o['/Parent']) if '/Parent' in o else None
        if actual!=parent: notes.append(f"{key} /Parent {actual} statt {parent} [C]")
        name='.'.join(filter(None,[prefix,str(o.get('/T',''))]))
        attrs=inherit.copy()
        for k in ('/FT','/Ff','/V','/DV','/MaxLen','/DA','/Q','/Opt'):
            if k in o: attrs[k]=[value(o[k]),key]
        kids=list(o.get('/Kids',[]) or [])
        merged=o.get('/Subtype')=='/Widget'
        branches=[]; ws=[]
        for kid in kids:
            c=kid.get_object()
            if not isinstance(kid,IndirectObject): notes.append(f"{key} direktes Kind [C]")
            if c.get('/Subtype')=='/Widget' and '/T' not in c and '/FT' not in c:
                ws.append(c)
            else: branches.append(kid)
        ft=attrs.get('/FT',[''])[0]
        flags=int(attrs.get('/Ff',[0])[0])
        kind={'/Tx':'text','/Sig':'signature','/Btn':'button' if flags&65536 else 'radiobutton' if flags&32768 else 'checkbox','/Ch':'combobox' if flags&131072 else 'listbox'}.get(ft,'?')
        if branches: kind='Gruppe'
        f=dict(id=key,name=name,kind=kind,parent=actual,kids=[ref(k.get_object()) for k in kids],keys=keys(o),attrs=attrs,widgets=[],aa=keys(o['/AA']) if '/AA' in o else [],indices=value(o['/I']) if '/I' in o else None)
        out['fields'].append(f)
        for entry in ('/Lock','/SV','/MK'):
            if entry in o: f[entry]=keys(o[entry])
        if merged and kids: notes.append(f'{key} Widget mit /Kids [C]')
        if branches and ws: notes.append(f'{key} gemischte Kinder [C]')
        if not branches:
            terminals[key]=name
            if not ft: notes.append(f'{key} kein wirksamer Feldtyp [C]')
        for w in ([o] if merged else [])+ws:
            z=widget(w,key,w is o)
            f['widgets'].append(z['id'])
            if w is not o and z['parent']!=key: notes.append(f"{z['id']} falsches /Parent [C]")
        if ft=='/Sig' and len(f['widgets'])>1: notes.append(f'{key} mehrere Signaturwidgets – PDF 2.0 [S]')
        if ft=='/Ch' and '/I' in o and '/Opt' in attrs and '/V' in attrs:
            opts=attrs['/Opt'][0]; vals=attrs['/V'][0]
            vals=vals if isinstance(vals,list) else [vals]
            try:
                exported=[opts[i][0] if isinstance(opts[i],list) else opts[i] for i in o['/I']]
                if sorted(exported)!=sorted(vals): notes.append(f"{key} /I ergibt {exported}, /V ist {vals} [W]")
            except (TypeError,IndexError): notes.append(f'{key} /I außerhalb /Opt [W]')
        for k in branches: walk(k,key,name,attrs)
    for r in ac.get('/Fields',[]) or []: walk(r,None,'',{})
    for k in pages:
        if k not in linked:
            out['orphan'].append(k); notes.append(f'{k} Seitenwidget ohne Feld [C]')
            widget(objects[k],None,False)
    for r in ac.get('/CO',[]) or []:
        k=ref(r.get_object())
        out['co'].append([k,terminals.get(k)])
        if k not in terminals: notes.append(f'{k} /CO-Ziel prüfen [D]')
    return out

def schema(x):
    widgets={z['id']:z for z in x['widgets']}
    return [[f['name'],f['kind'],[widgets[w]['at'][0][0] for w in f['widgets'] if widgets[w]['at']]] for f in x['fields'] if f['widgets']]
def ident(s): return digest(json.dumps(s).encode())[:16]
def prepare(work, edition):
    models={ident(schema(x)):schema(x) for x in read(work/'inventory.json').values() if x['widgets']}
    batch=[]
    for key,rows in models.items():
        doc=PdfWriter()
        doc.pdf_header = "%PDF-" + edition
        for i in range(max(n for _,_,pages in rows for n in pages)):
            doc.add_blank_page(612,792)
        with (work/(key+'.pdf')).open('wb') as stream: doc.write(stream)
        lines=[]
        counts=Counter()
        for name,kind,pages in rows:
            if not re.fullmatch(r'[A-Za-z0-9._-]+', name) or kind not in (
                'text', 'listbox', 'combobox', 'button', 'checkbox', 'radiobutton', 'signature'
            ):
                raise ValueError(f"Unsupported field in Acrobat fixture: {name!r}, {kind!r}")
            for n in pages:
                col,row=divmod(counts[n],25); counts[n]+=1
                left=20+140*col; top=770-row*30
                if left >= 560:
                    raise ValueError(f"Too many widgets on reference page {n}")
                lines.append("doc.addField('%s','%s',%s,[%d,%d,%d,%d]);"%(name,kind,n-1,left,top,left+110,top-20))
        batch.append([key,len(rows),''.join(lines)])
    dump(work/'models.json',batch)
    (work/'models.tsv').write_text(''.join('%s\t%d\t%s\n'%tuple(r) for r in batch),encoding='ascii')
    print(len(batch),'Acrobat models')
def index(doc):
    return {f['name']:f for f in doc['fields']}
def windex(doc):
    return {w['id']:w for w in doc['widgets']}
def ancestry(doc,f):
    parents={k['id']:k['name'] for k in doc['fields']}
    return parents.get(f['parent'],f['parent'])
def geometry(doc,f):
    widgets=windex(doc)
    return [f['kind'],ancestry(doc,f),[(widgets[i]['merged'],[a[0] for a in widgets[i]['at']]) for i in f['widgets']]]
def compare(x,y):
    a,b=index(x),index(y)
    if len(a)!=len(x['fields']) or len(b)!=len(y['fields']): return "Mehrdeutig"
    if a.keys()!=b.keys(): return "Feldbestand"
    if x['templates']: return "Vorlage"
    if any(geometry(x,f)!=geometry(y,b[n]) for n,f in a.items()):
        if sorted(schema(x))==sorted(schema(y)): return "Getrennt / vereint"
        return "Zuordnung"
    return "Baum gleich"
