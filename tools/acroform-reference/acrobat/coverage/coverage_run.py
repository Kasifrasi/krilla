"""Run independent Acrobat checks and reconcile them with the edition comparison."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile
from urllib.parse import unquote

from pypdf import PdfReader, PdfWriter

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
TOPICS = dict(fields="F", controls="C", signatures="S", actions="A")
EDITIONS = ("1.7", "2.0")


def setup(topic):
    path = HERE / (topic + ".py")
    return runpy.run_path(str(path)) if path.exists() else {}


def live(folder, topic, edition):
    folder.mkdir(parents=True, exist_ok=True)
    if topic == "conflicts":
        writer = PdfWriter(clone_from=folder / "controls.pdf")
        setup("controls")["conflicts"](writer)
    else:
        writer = PdfWriter()
        for _ in range(2):
            writer.add_blank_page(612, 792)
    writer.pdf_header = "%PDF-" + edition
    module = setup(topic)
    if "prepare" in module:
        module["prepare"](writer, edition)
    writer.write(folder / (topic + "-input.pdf"))
    with (folder / (topic + ".log")).open("wb") as stream:
        subprocess.run(["cscript.exe", "//nologo", HERE / "run.js", topic, edition],
                       cwd=folder, stdout=stream, stderr=subprocess.STDOUT, timeout=180, check=True)


def results(folder, topic, edition, jar):
    lines = (folder / (topic + ".log")).read_text(encoding="ascii").splitlines()
    if not lines or not lines[0].startswith("Acrobat "):
        raise ValueError(f"Invalid Acrobat log for {topic}")
    checks = {}

    def record(key, a, b, ok):
        if not key or key in checks:
            raise ValueError(f"Empty or duplicate key {key} in {topic}")
        checks[key] = dict(actual=str(a), expected=str(b), ok=ok)

    for line in lines[1:]:
        key, status, a, b = map(unquote, line.split(":"))
        if status != ("PASS" if a == b else "FAIL"):
            raise ValueError(line)
        record(key, a, b, status == "PASS")
    pdf = PdfReader(folder / (topic + ".pdf"))
    if pdf.pdf_header != "%PDF-" + edition or pdf.root_object.get("/Version", "/" + edition) != "/" + edition:
        raise ValueError(f"Unexpected version in {topic}")
    module = setup(topic)
    if "verify" in module:
        module["verify"](pdf, edition, lambda k, a, b: record("pdf:" + k, a, b, a == b))
    if "offline" in module:
        module["offline"](folder, edition, lambda k, a, b: record("fdf:" + k, a, b, a == b), jar)
    return checks

def mapping(rust_log):
    delta = HERE.parents[1] / "delta/build.py"
    generate = runpy.run_path(str(delta))["generate"]
    records = {row["id"]: row for row in generate(rust_log.read_text(encoding="utf-8"))}
    if len(records) != 435:
        raise ValueError("Reconcile the edition inventory before changing the scope")
    mapped = {}
    for topic, prefix in TOPICS.items():
        path = HERE / (topic + ".tsv")
        for line in path.read_text(encoding="utf-8").splitlines():
            uid, level, tokens, scope, oracle = line.split("\t")
            if uid in mapped or not (uid.startswith(prefix) or (topic == "controls" and uid == "W001")):
                raise ValueError(uid)
            keys = [] if tokens == "-" else tokens.split(",")
            if (level not in ("direct", "partial", "structural", "manual", "editorial")
                    or bool(keys) != (level in ("direct", "partial"))
                    or not scope or not oracle or len(keys) != len(set(keys))):
                raise ValueError(line)
            src = records[uid]
            mapped[uid] = dict(id=uid, topic=topic, category=src["category"], pdf17=src["pdf17"],
                               pdf20=src["pdf20"], comparison=src["comparison"], krilla=src["krilla"],
                               rust=src["rust"], rust_scope=src["evidence"], coverage=level,
                               scope=scope, oracle=oracle, keys=keys, procedure=src["procedure"])
    if mapped.keys() != records.keys():
        raise ValueError(f"Missing IDs: {records.keys() - mapped.keys()}")
    return list(mapped.values())


def inspect_edition(folder, edition, jar, vera):
    sys.path.insert(0, str(HERE.parent / "editions"))
    import suite
    docs = {}
    evidence = {}
    for topic in [*TOPICS, "conflicts", "formatting"]:
        path = folder / (topic + ".pdf")
        doc = suite.audit.inspect_pdf(path)
        docs[path] = doc
        checks = results(folder, topic, edition, jar)
        if topic == "formatting":
            evidence["fields"].update({"format:" + k: v for k, v in checks.items()})
        elif topic == "conflicts":
            evidence["controls"].update({"conflict:" + k: v for k, v in checks.items()})
        else:
            evidence[topic] = checks
    static = folder / "static-check.pdf"
    docs[static] = suite.audit.inspect_pdf(static)
    suite.pdfbox(jar, folder, {p: (doc, "-", "adobe") for p, doc in docs.items()})
    suite.features(vera, folder, "features", docs)
    suite.audit.dump(folder / "objects.json", {p.name: data for p, data in docs.items()})
    return evidence


def source(key):
    if key.startswith("fdf:"):
        return "FDF / offline"
    if key.startswith(("pdf:", "format:pdf:")):
        return "Saved PDF"
    return "Acrobat JS"


def reconcile(rows, evidence):
    used = {edition: {topic: set() for topic in TOPICS} for edition in EDITIONS}
    for row in rows:
        topic = row["topic"]
        row["sources"] = sorted({source(k) for k in row["keys"]})
        for edition in EDITIONS:
            checks = evidence[edition][topic]
            keys = [k for k in row["keys"] if not (edition == "1.7" and k in ("pdf:required-ap", "pdf:incomplete"))]
            missing = set(keys) - checks.keys()
            if missing:
                raise ValueError(f"{row['id']} PDF {edition}: missing {missing}")
            used[edition][topic].update(keys)
            row[edition] = ("N/A" if not keys else "PASS" if all(checks[k]["ok"] for k in keys)
                            else "FINDING")
    for edition, topics in evidence.items():
        for topic, checks in topics.items():
            orphan = checks.keys() - used[edition][topic]
            if orphan:
                raise ValueError(f"{edition} {topic}: unmapped observations {orphan}")


def table(file, rows):
    with file.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys(), delimiter="\t")
        writer.writeheader()
        for row in rows:
            writer.writerow({k: ",".join(v) if isinstance(v, list) else v for k, v in row.items()})


def report(out, rows, evidence):
    from collections import Counter
    reconcile(rows, evidence)
    table(out / "coverage.tsv", rows)
    checks = []
    for edition in EDITIONS:
        for topic, items in evidence[edition].items():
            for key, result in items.items():
                ids = [r["id"] for r in rows if r["topic"] == topic and key in r["keys"]]
                checks.append(dict(edition=edition, topic=topic, key=key, source=source(key), ids=ids, **result))
    table(out / "observations.tsv", checks)
    table(out / "findings.tsv", [c for c in checks if not c["ok"]] or
          [dict.fromkeys(checks[0], "")])
    profile = (HERE / "index.html").read_text(encoding="utf-8")
    payload = json.dumps(dict(rows=rows, evidence=evidence), ensure_ascii=False).replace("<", "\\u003c")
    (out / "index.html").write_text(profile.replace("/*DATA*/", payload), encoding="utf-8")
    print(Counter(r["coverage"] for r in rows))
    for edition in EDITIONS:
        print(edition, Counter(r[edition] for r in rows),
              Counter((c["source"], c["ok"]) for c in checks if c["edition"] == edition))
    print("Points with JS", sum("Acrobat JS" in r["sources"] for r in rows))
    print(out / "index.html", flush=True)
    return sum(not c["ok"] for c in checks)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-log", type=Path, required=True, help="Complete tests package log")
    parser.add_argument("--jar", type=Path, default=ROOT / "target/acrobat/pdfbox.jar")
    parser.add_argument("--vera", type=Path, default=ROOT / "target/acrobat/vera/verapdf.bat")
    parser.add_argument("--strict", action="store_true", help="Exit 1 after reporting any observed mismatch")
    args = parser.parse_args()
    rows = mapping(args.rust_log)
    jar, vera = args.jar.resolve(strict=True), args.vera.resolve(strict=True)
    (ROOT / "target").mkdir(exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="coverage-", dir=ROOT / "target"))
    print(out, flush=True)
    evidence = {}
    for edition in EDITIONS:
        folder = out / edition
        for topic in [*TOPICS, "conflicts", "formatting"]:
            live(folder, topic, edition)
        evidence[edition] = inspect_edition(folder, edition, jar, vera)
    findings = report(out, rows, evidence)
    if args.strict and findings:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
