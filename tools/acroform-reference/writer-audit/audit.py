"""Join the version delta to executed writer tests and inspect captured output."""
import argparse
import csv
import hashlib
import html
import re
import runpy
from collections import Counter, defaultdict
from pathlib import Path

from pypdf import PdfReader
from pypdf.generic import StreamObject

HERE = Path(__file__).resolve().parent
BASE = HERE.parent
ROOT = BASE.parents[1]
OUTSIDE = {"AD04", "AD05", "AD06"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        return list(csv.DictReader(stream, delimiter="\t"))


def write(path, rows):
    with path.open("w", encoding="utf-8", newline="") as stream:
        out = csv.DictWriter(stream, fieldnames=rows[0], delimiter="\t")
        out.writeheader()
        out.writerows(rows)


def inspect(form, edition, indexed=False):
    checks = Counter()

    def check(key, valid):
        require(valid, key)
        checks[key] += 1

    check("TR03", "/NeedAppearances" not in form)
    check("TR10", "/XFA" not in form)
    visited = set()

    def walk(ref, kind=None, flags=0):
        obj = ref.get_object()
        require(id(obj) not in visited, "duplicate field or widget")
        visited.add(id(obj))
        kind = obj.get("/FT", kind)
        flags = int(obj.get("/Ff", flags))
        kids = obj.get("/Kids", [])
        widget = obj.get("/Subtype") == "/Widget"

        def omit(key, entries):
            check(key, all(k not in obj for k in entries.split()))

        if kind == "/Btn":
            if indexed and obj.get("/T") in {"agree", "response"}:
                export = "same" if obj["/T"] == "agree" else "同"
                children = [k.get_object() for k in kids]
                check("indexed", obj["/Opt"] == [export, export]
                      and obj["/V"] == "/1" and obj["/DV"] == "/0"
                      and [child["/AS"] for child in children] == ["/Off", "/1"]
                      and all(set(child["/AP"]["/N"]) == {"/Off", f"/{i}"}
                              for i, child in enumerate(children)))
            events = obj["/AA"] if "/AA" in obj else {}
            check("TR22", set(events).isdisjoint({"/K", "/F", "/V", "/C"}))
            omit("BT10", "/DA")
            omit("BT11", "/Q /DS /RV")
            if flags & (1 << 16):
                omit("BT01", "/V /DV")
        if kind == "/Ch":
            omit("TX19", "/DS /RV")
        if kind == "/Sig":
            omit("SG01", "/V")
            omit("SG02", "/DV")
            omit("SG04", "/DA /Q /DS /RV")
            if edition == "2.0" and "/T" in obj:
                count = int(widget) + sum(k.get_object().get("/Subtype") == "/Widget"
                                          and "/T" not in k.get_object() for k in kids)
                check("SG25", count <= 1)
        if widget:
            check("types", kind in ("/Tx", "/Btn", "/Ch", "/Sig"))
            checks[kind] += 1
            omit("WG13", "/CA /ca")
            omit("WG14", "/C")
            omit("WG15", "/PMD")
            check("WG18", not int(obj.get("/F", 0)) & 65)
            check("WG29", "/BS" in obj and "/Border" not in obj)
            normal = obj["/AP"]["/N"]
            single = isinstance(normal, StreamObject)
            streams = [normal] if single else [v.get_object() for v in normal.values()]
            check("WG20", streams and all(isinstance(s, StreamObject)
                                         and s.get("/Subtype") == "/Form" for s in streams))
            if kind == "/Btn":
                role = (flags >> 15) & 3
                check("roles", role != 3 and (role == 2 or not single))
                checks[("checkbox", "radio", "push")[role]] += 1
                if role != 2:
                    check("states", obj["/AS"] in normal and
                          (len(normal) == 1 or "/Off" in normal))
                    if "/Off" in normal:
                        checks["off"] += 1
        for child in kids:
            walk(child, kind, flags)

    for ref in form["/Fields"]:
        walk(ref)
    return checks


def corpus(folder):
    cases = read(folder / "results.tsv")
    catalog = runpy.run_path(str(BASE / "acrobat/editions/suite.py"))["catalog"]()
    def key(r):
        return r["edition"], r["section"], r["fixture"]
    require(Counter(map(key, cases)) == Counter(map(key, catalog)), "incomplete capture")
    counts = defaultdict(Counter)
    details = []
    for row in cases:
        edition, section, fixture = key(row)
        path = folder / edition / section / (fixture + ".pdf")
        require(hashlib.sha256(path.read_bytes()).hexdigest() == row["sha256"], path)
        require(row["pdfbox"] == row["vera_features"] == "PASS", path)
        doc = PdfReader(path)
        try:
            indexed = fixture.startswith("button_exports")
            checks = inspect(doc.root_object["/AcroForm"], edition, indexed)
            if indexed:
                require(checks["indexed"] == 2, "expected indexed checkbox and radio")
            require(checks["WG20"] == int(row["widgets"]), "widget count")
        except Exception as error:
            raise ValueError(f"{path}: {error}") from error
        for probe, count in checks.items():
            counts[probe][edition] += count
        details.append(dict(edition=edition, section=section, fixture=fixture,
                            sha256=row["sha256"], widgets=row["widgets"],
                            rust=row["rust"], pdfbox=row["pdfbox"], vera_features=row["vera_features"],
                            vera_profile=row["vera_profile"],
                            probes=" ".join(f"{p}={n}" for p, n in sorted(checks.items()))))
    for k in ("/Tx", "/Btn", "/Ch", "/Sig", "checkbox", "radio", "push", "off"):
        require(sum(counts[k].values()), k)
    require(all(counts["indexed"][e] for e in ("1.7", "2.0")), "missing indexed cases")
    return counts, details


def mapping():
    result = {}
    for path in sorted(HERE.glob("*.tsv")):
        with path.open(encoding="utf-8-sig", newline="") as stream:
            for uid, role, proof, refs, scope in csv.reader(stream, delimiter="\t"):
                require(uid not in result and scope.strip(), uid)
                require(role in {"writer", "omission", "external", "consumer", "editorial"}, uid)
                if role in {"writer", "omission"}:
                    require(proof in {"direct", "partial"} and refs != "-", uid)
                else:
                    require(proof == "na" and refs == "-", uid)
                result[uid] = role, proof, refs, scope
    return result

# Detect changes in the meaning or order of numbered comparisons.
DELTA = "7c045bc56254b15abfb4ff38c246edf084ff1fea4bd309181d2102eb9f4e6f43"


def test_index(passed, rows, topics, details):
    """Keep regression coverage separate from the normative denominator."""
    refs = defaultdict(set)
    for r in rows + topics:
        for test in r["passed"].split():
            refs[test].add(r["id"])
    for fixture in details:
        refs[fixture["rust"]].add(fixture["fixture"])
    editions = BASE / "acrobat/editions"
    for r in read(editions / "boundaries.tsv"):
        refs[r["rust"]].add("boundary/" + r["section"])
    for r in read(editions / "regressions.tsv"):
        require(r["rust"] in passed, r["rust"])
        refs[r["rust"]].add("supplementary/" + r["focus"] + "/" + r["section"])
    return [dict(test=name, references=" ".join(sorted(refs[name])) or "unassigned")
            for name in sorted(passed) if name.startswith("form::")]


def audit(folder, out):
    log = (folder / "rust.log").read_text(encoding="utf-8")
    passed = re.findall(r"^test (\S+)(?: - should panic)? \.\.\. ok$", log, re.M)
    require(f"test result: ok. {len(passed)} passed; 0 failed" in log, "incomplete test log")
    require(len(passed) == len(set(passed)), "duplicate Rust results")
    checks = runpy.run_path(str(BASE / "check-writer.py"))
    keys, tests, ids = checks["read_map"]()
    checks["check_requirements"](ids)
    digest = hashlib.sha256("\n".join(sorted(keys)).encode()).hexdigest()
    require(digest == checks["KEYS_SHA256"], "object inventory changed")
    delta = list(runpy.run_path(str(BASE / "delta/build.py"))["generate"](log))
    identity = "".join(f"{r['id']}|{r['line17']}|{r['line20']}|{r['comparison']}\n"
                       for r in delta)
    require(hashlib.sha256(identity.encode()).hexdigest() == DELTA, "review delta mappings")
    assignments = mapping()
    require(set(assignments) == {r["id"] for r in delta}, "missing or extra provision")
    counts, details = corpus(folder)
    by_name = defaultdict(list)
    for name in passed:
        by_name[name.split("::")[-1].removesuffix("_snapshot")].append(name)

    rows = []
    links = defaultdict(list)
    for r in delta:
        uid = r["id"]
        role, proof, refs, scope = assignments[uid]
        evidence = []
        for ref in refs.split(","):
            if ref.startswith("@"):
                require(sum(counts[ref[1:]].values()), ref)
                evidence.append(ref)
            elif ref != "-":
                require(len(by_name[ref]) == 1, (uid, ref))
                evidence.extend(by_name[ref])
        for topic in r["writer"].split():
            links[topic].append(uid)
        rows.append(dict(id=uid, role=role, proof=proof, topic=r["topic"],
                         category=r["category"], pdf17=r["pdf17"], pdf20=r["pdf20"],
                         comparison=r["comparison"], assertion=scope,
                         passed=" ".join(evidence), writer=r["writer"],
                         line17=r["line17"], line20=r["line20"]))

    topics = []
    for r in read(BASE / "writer.tsv"):
        key = r["id"]
        state = "external" if key in OUTSIDE else {
            "yes": "implemented", "partial": "bounded", "omit": "omission"
        }[r["status"]]
        names = [checks["reference"](t, test=True) for t in r["tests"].split() if t != "-"]
        if key in {"SG01", "SG02", "SG03", "SG04"}:
            names.extend(by_name["signature_field_and_widget_references"])
        require(set(names) <= set(passed), key)
        if state != "external":
            require(names or all(counts[key][e] for e in ("1.7", "2.0")), key)
        topics.append(dict(id=key, profile=state, clause=r["clause"], keys=r["keys"],
                           implementation=r["implementation"], passed=" ".join(sorted(set(names))),
                           probes17=counts[key]["1.7"], probes20=counts[key]["2.0"],
                           related=" ".join(links[key]), assessment=r["assessment"]))

    relevant = [r for r in rows if r["proof"] != "na"]
    sig = [r for r in rows if r["topic"] == "signatures"]
    out.mkdir(parents=True, exist_ok=True)
    for name, items in [("provisions", rows), ("writer-only", relevant),
                        ("signatures", sig), ("writer-topics", topics), ("fixtures", details)]:
        write(out / (name + ".tsv"), items)
    write(out / "test-index.tsv", test_index(passed, rows, topics, details))
    (out / "passed-tests.txt").write_text("\n".join(sorted(passed)) + "\n", encoding="utf-8")
    for suffix in ("17", "20"):
        subset = [r for r in relevant if r["line" + suffix] != "-" or r["id"] == "W001"]
        write(out / f"writer-{suffix}.tsv", subset)
    summary = Counter((r["role"], r["proof"]) for r in rows)
    print(summary, Counter(r["profile"] for r in topics))
    print(len(passed), "Rust tests,", len(details), "files,", sum(counts["WG20"].values()), "widgets")
    report(out, rows, topics, len(passed), details)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path, help="complete editions suite result directory")
    parser.add_argument("--out", type=Path, default=ROOT / "output/pdf/acroform-writer")
    args = parser.parse_args()
    audit(args.capture, args.out)


def report(out, rows, topics, passed, details):
    def size(**filters):
        return sum(all(r[k] == v for k, v in filters.items()) for r in rows)

    active = size(role="writer")
    omitted = size(role="omission")
    partial = size(proof="partial")
    profile = Counter(r["profile"] for r in topics)
    widgets = sum(int(r["widgets"]) for r in details)
    escape = html.escape
    articles = []
    for r in rows:
        meta = " · ".join(r[k] for k in ("topic", "category", "role", "proof"))
        refs = "".join(f"<code>{escape(t)}</code>" for t in r["passed"].split())
        articles.append(f"""<article id="{r['id']}" data-role="{r['role']}"
          data-topic="{r['topic']}" data-proof="{r['proof']}">
        <b>{r['id']}</b> {escape(meta)}<h3>{escape(r['comparison'])}</h3>
        <div>1.7 · {escape(r['pdf17'])}</div><div>2.0 · {escape(r['pdf20'])}</div>
        <p>{escape(r['assertion'])}</p>{refs}<small>{escape(r['writer'])}</small></article>""")
    page = f"""<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Krilla · AcroForm writer evidence</title><style>
body{{font:16px/1.5 system-ui;color:#172d39;background:#f3f6f7;max-width:980px;margin:auto;padding:3vw}}
a,b,h2{{color:#006454}}h1{{line-height:1.15}}h3{{margin:8px 0;font-size:17px}}
article,header{{background:white;border-radius:10px;padding:20px;margin:12px 0;overflow-wrap:anywhere}}
article[data-proof=partial]{{border-left:6px solid #d78016}}
small,code{{display:block;margin-top:6px}}code{{color:#006454}}div,small{{color:#526774}}
nav{{position:sticky;top:0;background:#173947;color:white;padding:10px;border-radius:8px}}
input,select{{font:inherit;padding:5px;max-width:100%;margin:3px}}
</style><header><b>KRILLA / ISO 32000-1:2008 · ISO 32000-2:2020 EC3</b>
<h1>AcroForm writer evidence</h1>
<h2>{active + omitted} writer and omission rows across {len(rows)} comparisons</h2>
<p>{active} writer provisions include {active - partial} direct and {partial} bounded checks.
{omitted} deliberate omissions have separate negative checks.
Excluded from this denominator are {size(role="consumer")} consumer rules,
{size(role="external")} external tasks and {size(role="editorial")} editorial changes.</p>
<p>Direct means the stated output or rejection is tested within the supported profile.
One test may cover several rows. Edition lists show applicability by clause, without implying independent executions for each version. Coverage does not establish complete ISO conformance.
A006 covers selected URL syntax. C014 exercises indexed copies under one interpretation
of the value and appearance rule.</p>
<p>{passed} Rust tests passed across the tests crate. {len(details)} captured PDFs and
{widgets} widgets were inspected. @ identifies a parser check in the fixture ledger.
PDFBox and veraPDF feature extraction are cross-checks. Profile validation applies only
where indicated. Acrobat comparisons are reported separately by the edition suite.</p>
<p><a href="writer-only.tsv">Writer evidence</a> · <a href="writer-17.tsv">PDF 1.7 scope</a> · <a href="writer-20.tsv">PDF 2.0 scope</a> · <a href="provisions.tsv">All comparisons</a> ·
<a href="fixtures.tsv">Fixture ledger</a> · <a href="test-index.tsv">Form test index</a> · <a href="passed-tests.txt">Rust results</a></p>
<h2>Separate writer inventory</h2><p><a href="writer-topics.tsv">{len(topics)} topics</a>
include {profile['implemented']} implemented, {profile['bounded']} bounded,
{profile['omission']} intentionally omitted and {profile['external']} external.
Topics overlap the comparisons and also cover related dictionaries. Test links identify
executed cases. They do not measure each possible parameter combination.</p>
<h2>Unsigned signature fields</h2>
<p><a href="signatures.tsv">{size(topic='signatures')} signature comparisons</a> include
{size(topic='signatures',role='writer')} writer rules and
{size(topic='signatures',role='omission')} deliberate omissions.
Fields, widgets, locks and seed values describe the unsigned document.
A signer must create the signature value, process credentials and apply the requested
constraints. Verification and later revisions require separate software.
See S010 for the PDF 2.0 single-widget rule and S091 for policy digest interpretation.</p>
</header><nav>
<select id="role" aria-label="Role"><option value="relevant">Writer + omissions</option>
<option value="">All roles</option><option>writer</option><option>omission</option>
<option>consumer</option><option>external</option><option>editorial</option></select>
<select id="topic" aria-label="Area"><option value="">All areas</option>
<option>fields</option><option>controls</option><option>actions</option>
<option>signatures</option><option>widgets</option></select>
<select id="proof" aria-label="Evidence"><option value="">All evidence</option>
<option>direct</option><option>partial</option><option>na</option></select>
<input type="search" aria-label="Search" placeholder="ID, clause, test…"> <output></output>
</nav>{''.join(articles)}<script>""" + """
const all = Array.from(document.querySelectorAll('article'));
const get = s => document.querySelector(s);
function filter() {
  let n = 0;
  for (const a of all) {
    const role = get('#role').value;
    a.hidden = (role === 'relevant' ? a.dataset.proof === 'na' : role && role !== a.dataset.role)
      || ['topic','proof'].some(k => get('#'+k).value && get('#'+k).value !== a.dataset[k])
      || !a.textContent.toLowerCase().includes(get('input').value.trim().toLowerCase());
    if (!a.hidden) n++;
  }
  get('output').textContent = n + ' / ' + all.length;
}
document.addEventListener('input', filter);
filter();
</script></html>"""
    (out / "index.html").write_text(page, encoding="utf-8")


if __name__ == "__main__":
    main()
