"""Run one AcroForm edition, one ISO section, or the complete mirrored corpus."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict

from pypdf import PdfReader, PdfWriter

HERE = Path(__file__).resolve().parent
ACROBAT = HERE.parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ACROBAT))
import structure as audit

CLAUSES = {
    "fields": ("12.7.3", "12.7.4"),
    "buttons": ("12.7.4.2", "12.7.5.2"),
    "text": ("12.7.4.3", "12.7.5.3"),
    "choices": ("12.7.4.4", "12.7.5.4"),
    "signatures": ("12.7.4.5", "12.7.5.5"),
    "actions": ("12.7.5", "12.7.6"),
    "templates": ("12.7.6", "12.7.7"),
    "widgets": ("12.5.6.19", "12.5.6.19"),
    "accessibility": ("14.8 / UA-1", "14.8 / UA-2"),
}
# The relaxed fixtures intentionally omit the UA declaration. Compare the
# failed rules, not just the CLI exit code. See .github/validate_pdfs.py.
NEGATIVE = {
    "wrong_parent": "7.18.4/1", "shared_parent": "7.18.4/2",
    "missing_widget_alt": "7.18.1/3", "wrong_parent_UA2": "8.10.1/1",
    "shared_parent_UA2": "8.10.1/2", "no_contents_UA2": "8.10.2.3/1",
    "widget_event_merged_UA2": "8.10.2.3/2", "widget_event_separate_UA2": "8.10.2.3/2",
    "merged_field_event_UA2": "8.10.2.3/2",
}


def run(cmd, cwd, log, *, env=None, codes=(0,), timeout=600):
    with log.open("wb") as stream:
        result = subprocess.run(cmd, cwd=cwd, env=env, stdout=stream, stderr=subprocess.STDOUT,
                                timeout=timeout)
    if result.returncode not in codes:
        raise RuntimeError(f"{cmd[0]} returned {result.returncode}. See {log}")


def catalog():
    with (HERE / "cases.tsv").open(encoding="utf-8") as file:
        rows = list(csv.DictReader(file, delimiter="\t"))
    if not rows or len({r["fixture"] for r in rows}) != len(rows):
        raise ValueError("Empty catalog or duplicate fixture")
    for r in rows:
        if not re.fullmatch(r"[a-zA-Z0-9_]+", r["fixture"]) or r["section"] not in CLAUSES:
            raise ValueError(r)
        r["clause"] = CLAUSES[r["section"]][("1.7", "2.0").index(r["edition"])]
    return rows


def boundary_tests(rows):
    with (HERE / "boundaries.tsv").open(encoding="utf-8") as file:
        rules = list(csv.DictReader(file, delimiter="\t"))
    for rule in rules:
        if rule["section"] not in CLAUSES or rule["edition"] not in ("both", "1.7", "2.0"):
            raise ValueError(rule)
    return {rule["rust"] for rule in rules if any(
        rule["edition"] in ("both", r["edition"]) and rule["section"] == r["section"]
        for r in rows)}


def regressions(rows):
    """Select additional Rust checks by area without claiming an ISO edition."""
    sections = {row["section"] for row in rows}
    selected = {}
    seen = set()
    with (HERE / "regressions.tsv").open(encoding="utf-8") as file:
        for case in csv.DictReader(file, delimiter="\t"):
            name = case["rust"]
            if (case["section"] not in CLAUSES or not name.startswith("form::")
                    or name in seen or not case["focus"]):
                raise ValueError(case)
            seen.add(name)
            if case["section"] in sections:
                selected[name] = case["focus"]
    return selected


def rust(rows, out, full, include_regressions):
    env = dict(os.environ, STORE="1", KRILLA_TEST_STORE=str(out / "capture"))
    env.pop("REPLACE", None)
    extra = regressions(rows) if include_regressions else {}
    tests = sorted({row["rust"] for row in rows} | boundary_tests(rows) | set(extra))
    command = ["cargo", "test", "--locked", "--color", "never", "-p", "tests"]
    if not full:
        command += ["--", "--exact", *tests]
    run(command, ROOT, out / "rust.log", env=env)
    log = (out / "rust.log").read_text(encoding="utf-8", errors="replace")
    passed = set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. ok$", log, re.M))
    if set(tests) - passed:
        raise ValueError(f"Missing test results {set(tests) - passed}")
    store = out / "capture/snapshots"
    if full:
        actual = set()
        for file in store.glob("*.pdf"):
            doc = PdfReader(file)
            if doc.pdf_header in ("%PDF-1.7", "%PDF-2.0") and "/AcroForm" in doc.root_object:
                actual.add(file.stem)
        diff = actual ^ {r["fixture"] for r in rows}
        if diff:
            raise ValueError(f"Update cases.tsv for {sorted(diff)}")
    for row in rows:
        name = row["fixture"]
        if (store / (name + ".test")).read_text() != row["rust"]:
            raise ValueError(f"Producer changed for {name}")
        folder = out / row["edition"] / row["section"]
        folder.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(store / (name + ".pdf"), folder / (name + ".pdf"))
    print(f"{len(passed)} Rust tests passed. {len(rows)} selected fixtures.", flush=True)


def references(rows, folder, edition):
    work = folder / "references"
    work.mkdir()
    models, pairs = {}, []
    for row in rows:
        name = row["fixture"]
        doc = audit.inspect_pdf(folder / row["section"] / (name + ".pdf"))
        if doc["version"] != "%PDF-" + edition or doc["override"] not in ("", "/" + edition):
            raise ValueError(f"Unexpected version in {name}")
        if name.startswith(("Pdf17_", "Pdf20_")):
            pairs.append(row["section"])
            blank = PdfWriter()
            blank.pdf_header = "%PDF-" + edition
            blank.add_blank_page(612, 792)
            blank.write(work / ("blank-" + row["section"] + ".pdf"))
        else:
            models[name] = doc
    audit.dump(work / "inventory.json", models)
    audit.prepare(work, edition)
    if pairs:
        run(["cscript.exe", "//nologo", HERE / "run-pairs.js", *pairs], work, work / "pairs.log")
    if models:
        for script in ("models", "populate"):
            run(["cscript.exe", "//nologo", ACROBAT / (script + ".js")], work, work / (script + ".log"))


def vera(cli, folder, batch, paths, flags, codes=(0,)):
    """Keep XML and stderr separate. Require exactly one job per input file."""
    path = folder / (batch + ".xml")
    args = [cli, "--format", "xml", "--loglevel", "0", *flags, *(p.relative_to(folder) for p in sorted(paths))]
    with path.open("wb") as stream, path.with_suffix(".log").open("wb") as err:
        result = subprocess.run(args, cwd=folder, stdout=stream, stderr=err, timeout=600)
    if result.returncode not in codes:
        raise RuntimeError(f"veraPDF exited with {result.returncode} for {path}")
    jobs = {}
    for job in ET.parse(path).findall("./jobs/job"):
        name = (folder / job.findtext("item/name")).resolve()
        if name in jobs:
            raise ValueError(f"Duplicate veraPDF result {name}")
        jobs[name] = job
    if jobs.keys() != set(paths):
        raise ValueError(f"Unexpected veraPDF inputs for {path}: {jobs.keys() ^ set(paths)}")
    return jobs


def verify_profiles(cli, folder, cases):
    """Plain PDF is covered by feature extraction only, never by fallback PDF/A-1b."""
    result = defaultdict(list)
    positive = {p: r["profiles"].split(";") for p, r in cases.items() if r["profiles"] != "-"}
    if positive:
        for path, job in vera(cli, folder, "profiles", positive, []).items():
            checks = job.findall("validationReport")
            actual = sorted(c.get("profileName").removesuffix(" validation profile") for c in checks)
            if actual != positive[path] or any(c.get("jobEndStatus") != "normal" or
                                               c.get("isCompliant") != "true" for c in checks):
                raise ValueError(f"Unexpected profile validation for {path}: {actual}")
            result[path].append("PASS " + ";".join(actual))
    negative = [p for p in cases if p.stem in NEGATIVE]
    if negative:
        ua = "ua1" if folder.name == "1.7" else "ua2"
        for path, job in vera(cli, folder, "negative", negative, ["-f", ua], (0, 1)).items():
            checks = job.findall("validationReport")
            if len(checks) != 1 or checks[0].get("jobEndStatus") != "normal" or checks[0].get("isCompliant") != "false":
                raise ValueError(f"Expected {ua} failure for {path}")
            failed = {rule.get("clause") + "/" + rule.get("testNumber")
                      for rule in checks[0].findall("./details/rule[@status='failed']")}
            if failed != {"5/1", NEGATIVE[path.stem]}:
                raise ValueError(f"Unexpected {ua} failures for {path}: {failed}")
            result[path].append("EXPECTED " + ua + " " + NEGATIVE[path.stem])
    return result


def features(cli, folder, batch, docs):
    jobs = vera(cli, folder, batch, docs, ["--off", "-x", "interactiveFormField,annotations,lowLevelInfo"])
    for path, job in jobs.items():
        doc = docs[path]
        expected = sorted(f["name"] for f in doc["fields"])
        names = sorted(f.text for f in job.findall(".//interactiveFormField/fullyQualifiedName"))
        # veraPDF counts page annotations, PDFBox also traverses hidden templates.
        visible = sum(1 for w in doc["widgets"] if any(a[0] <= doc["pages"] for a in w["at"]))
        widgets = job.findall("featuresReport/annotations/annotation[subType='Widget']")
        version = job.findtext("featuresReport/lowLevelInfo/pdfVersion")
        if names != expected or len(widgets) != visible or version != folder.name:
            raise ValueError(f"{path}: veraPDF fields, visible widgets or version differ")


def pdfbox(jar, folder, documents):
    lines = []
    for path, (doc, section, source) in documents.items():
        nodes = len(doc["fields"]) + sum(not w["merged"] for w in doc["widgets"])
        lines.append("\t".join([str(path), str(len(doc["widgets"])), str(nodes),
                                folder.name, section, source]))
    table = folder / "pdfbox.tsv"
    table.write_text("\n".join(lines) + "\n", encoding="utf-8")
    log = folder / "pdfbox.log"
    run(["java", "-Dpdfbox.fontcache=" + str(folder), "-cp", jar, ACROBAT / "AuditObjects.java", table],
        folder, log)
    if f"matched={len(lines)} failed=0" not in log.read_text(encoding="utf-8", errors="replace"):
        raise ValueError(f"Incomplete PDFBox audit {log}")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(rows, folder, args):
    cases = {folder / r["section"] / (r["fixture"] + ".pdf"): r for r in rows}
    docs, refs, documents = {}, {}, {}
    for path, r in cases.items():
        section = r["section"]
        pair = r["fixture"].startswith(("Pdf17_", "Pdf20_"))
        doc = docs[path] = audit.inspect_pdf(path)
        if doc["notes"] or doc["version"] != "%PDF-" + folder.name or doc["override"] not in ("", "/" + folder.name):
            raise ValueError(f"{path}: {doc['notes']} or unexpected PDF version")
        documents[path] = (doc, section if pair else "-", "krilla")
        r.update(sha256=sha(path), widgets=len(doc["widgets"]), reference="", reference_sha256="",
                 adobe="SKIPPED", adobe_notes="", protocol="paired" if pair else "topology")
        if args.without_adobe:
            continue
        model = "pair-" + section if pair else "filled-" + audit.ident(audit.schema(doc))
        ref = folder / "references" / (model + ".pdf")
        if ref not in refs:
            refs[ref] = audit.inspect_pdf(ref)
        other = refs[ref]
        documents[ref] = (other, section if pair else "-", "adobe")
        comparison = audit.compare(doc, other)
        if sorted(audit.schema(doc)) != sorted(audit.schema(other)):
            raise ValueError(f"Different visible field definitions in {path} and {ref}")
        if comparison == "Feldbestand":
            missing = set(audit.index(doc)) - set(audit.index(other))
            if not missing or any(audit.index(doc)[key]["widgets"] for key in missing):
                raise ValueError(f"Unexpected field inventory difference in {path}")
        elif comparison not in ("Baum gleich", "Getrennt / vereint", "Vorlage"):
            raise ValueError(f"Unexpected topology in {path}: {comparison}")
        if pair and comparison != "Baum gleich":
            raise ValueError(f"Unexpected paired layout in {path}")
        r.update(reference=ref.name, reference_sha256=sha(ref), adobe=comparison,
                 adobe_notes=" | ".join(other["notes"]))
    pdfbox(args.jar, folder, documents)
    features(args.vera, folder, "features", docs)
    if refs:
        features(args.vera, folder, "adobe-features", refs)
    profiles = verify_profiles(args.vera, folder, cases)
    for path, r in cases.items():
        r.update(pdfbox="PASS", vera_features="PASS",
                 vera_profile=" | ".join(profiles[path]) or "N/A")
    audit.dump(folder / "objects.json", {p.name: data for p, (data, _, _) in documents.items()})
    return len(refs)


def report(rows, out):
    with (out / "results.tsv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys(), delimiter="\t")
        writer.writeheader()
        writer.writerows(rows)
    lines = ["# AcroForm verification", "",
             "All listed Krilla examples passed their Rust producer, PDFBox object audit and "
             "veraPDF feature checks. Profile counts are per file. Expected failures are separate. "
             "One file can have both a positive PDF/A check and a negative PDF/UA check.", "",
             "| Edition | ISO section | Topic | PDFs | Adobe comparisons | Profiles | Expected failures |",
             "|---|---|---|---:|---:|---:|---:|"]
    for edition, section in sorted({(r["edition"], r["section"]) for r in rows}):
        group = [r for r in rows if (r["edition"], r["section"]) == (edition, section)]
        counts = [len(group), sum(bool(r["reference"]) for r in group),
                  sum("PASS" in r["vera_profile"] for r in group),
                  sum("EXPECTED" in r["vera_profile"] for r in group)]
        lines.append(f"| {edition} | {group[0]['clause']} | [{section}]({edition}/{section}/) | "
                     + " | ".join(map(str, counts)) + " |")
    lines += ["", "## Adobe comparison", ""]
    for key, n in Counter(r["adobe"] for r in rows).items():
        lines.append(f"- {key} — {n}")
    lines += ["", "The Adobe comparison concerns field hierarchy, type and placement. "
              "Different merged layouts are recorded. Hidden templates use ordinary reference pages. "
              "Fields without widgets cannot be constructed by addField. The paired cases also "
              "have independent value and dictionary checks. Appearance diagnostics for Acrobat "
              "are retained in results.tsv and objects.json. A match does not imply identical rendering.",
              "", "## Reference observations", ""]
    for r in rows:
        if r["adobe_notes"]:
            lines.append(f"- {r['edition']} / {r['fixture']} — {r['adobe_notes']}")
    (out / "README.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    for row in rows:
        row["boundaries"] = sorted(boundary_tests([row]))
    template = (HERE / "index.html").read_text(encoding="utf-8")
    payload = json.dumps(rows, ensure_ascii=False).replace("<", "\\u003c")
    (out / "index.html").write_text(template.replace("/*DATA*/", payload), encoding="utf-8")
    print(out / "results.tsv")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--edition", choices=["1.7", "2.0"])
    parser.add_argument("--paired", action="store_true", help="only the independent paired examples")
    parser.add_argument("--section", choices=CLAUSES)
    parser.add_argument("--without-adobe", action="store_true", help="explicitly skip Acrobat comparisons")
    parser.add_argument("--jar", type=Path, default=ROOT / "target/acrobat/pdfbox.jar")
    parser.add_argument("--vera", type=Path, default=ROOT / "target/acrobat/vera/verapdf.bat")
    parser.add_argument("--roundtrip", action="store_true",
                        help="also edit, save and reopen the complete Acrobat fixture set")
    args = parser.parse_args()
    full = not (args.edition or args.section or args.paired)
    if args.roundtrip and (args.without_adobe or not full):
        parser.error("--roundtrip requires both editions, all sections and Acrobat")
    if args.roundtrip and not shutil.which("pwsh"):
        parser.error("--roundtrip requires PowerShell 7")
    args.jar = args.jar.resolve(strict=True)
    args.vera = args.vera.resolve(strict=True)
    if not args.without_adobe and not shutil.which("cscript.exe"):
        parser.error("Acrobat requires Windows Script Host. Use --without-adobe for a partial run.")
    rows = [r for r in catalog() if (not args.edition or r["edition"] == args.edition)
            and (not args.section or r["section"] == args.section)
            and (not args.paired or r["fixture"].startswith(("Pdf17_", "Pdf20_")))]
    if not rows:
        parser.error("No cases selected")
    (ROOT / "target").mkdir(exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="acroform-editions-", dir=ROOT / "target"))
    print(out, flush=True)
    rust(rows, out, full, include_regressions=not (args.edition or args.paired))
    for edition in sorted({r["edition"] for r in rows}):
        group = [r for r in rows if r["edition"] == edition]
        folder = out / edition
        if not args.without_adobe:
            references(group, folder, edition)
        count = verify(group, folder, args)
        print(f"PDF {edition}: {len(group)} Krilla PDFs, {count} Acrobat references", flush=True)
    report(rows, out)
    if full:
        run([sys.executable, ACROBAT / "inspect_forms.py", out / "capture/snapshots"],
            ROOT, out / "form-objects.log")
        run([sys.executable, ACROBAT.parent / "writer-audit/audit.py", out, "--out", out / "writer"],
            ROOT, out / "writer.log")
        print(out / "writer/index.html")
    if args.roundtrip:
        run(["pwsh", "-NoProfile", "-File", ACROBAT / "roundtrip/roundtrip.ps1",
             "-PdfBox", args.jar, "-Snapshots", out / "capture/snapshots"],
            ROOT, out / "roundtrip.log", timeout=1200)
        print(out / "roundtrip.log")


if __name__ == "__main__":
    main()
