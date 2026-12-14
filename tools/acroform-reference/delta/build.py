"""Build the offline AcroForm edition comparison after a tests-crate run."""
import argparse
import csv
import hashlib
import json
import re
import runpy
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE = HERE.parent
ROOT = BASE.parents[1]
CATEGORIES = "Added Removed Changed Deprecated Clarified Editorial Unchanged".split()
HASHES = {
    "requirements.tsv": "1dd949c017ced60e6dccff26952815323c749b13cbe6139b6bceb5c666b3e9a5",
    "requirements-2.0.tsv": "85ee7cb948bfe4fcb588f3a785e4a2ec36c6c463a04903c51985cf633956c3b8",
    "writer.tsv": "14a807df888fd2ba290aaf59a2edb831042a650a4e8243fda3561dca5149d1d9",
}
# Inclusive end line : printed page or span. A span covers the enclosing
# paragraph/table including continuations. Matrix page hints can be inaccurate.
PAGES = [
    """8:430–431 18:431–432 22:432 37:432–433 42:433 45:434 65:434–436
    73:436 78:436–437 88:437–438 93:438 101:439 102:440 107:440–441
    110:441 114:441–442 115:442–443 131:443–444 132:444 141:444–445
    148:445 150:445–446 160:446–447 166:447 189:447–449 203:449–451
    204:451 212:451–452 228:452–454 234:454–455 240:455 249:456
    252:456–457 255:457 259:458 267:459–460 268:460 269:461 275:461–462
    280:463 283:464 287:464–465""",
    """7:528 12:528–529 25:529–530 29:530 32:530–531 46:531–532
    51:532 55:532–533 89:533–535 90:535 97:535–536 106:536–537 109:537
    116:538–539 117:539 128:539–540 133:540–541 134:541 135:541–542
    143:542 147:542–543 153:543 155:543–544 166:544 175:544–545
    176:545 177:545–546 187:546 196:547 206:548 213:549–550 215:551 220:550 226:551
    237:552–553 253:553–554 259:554–555 265:555–556 268:556–557 277:557–558
    278:557–558 281:558–559 284:559 292:560–562 293:561–562 294:562
    297:562–563 300:564 301:564–565 305:565 307:566 308:566–567 309:567"""
]
MISSING = {
    2: "§12.7.1 p.430", 7: "§12.7.1 p.430", 15: "§12.7.2 T218 p.431",
    23: "§12.7.8 pp.464–465", 32: "§12.7.3.1 pp.432–433",
    237: "§12.7.5.2 T236 pp.451–452", 309: "§12.7.1 p.430 and PrintField p.609",
}
OTHER = {47: "§12.7.4.3 pp.533–535", 189: "§12.7.5.5 T237 pp.545–548",
         269: "§12.7.8.3.1 T248 p.562"}


def read(path):
    text = path.read_text(encoding="utf-8")
    if path.name in HASHES and hashlib.sha256(text.encode()).hexdigest() != HASHES[path.name]:
        raise ValueError(f"{path} changed. Review mappings before updating fingerprints.")
    return [line.split("\t") for line in text.splitlines()]


def ids(value):
    return [] if value == "-" else list(map(int, value.split(",")))


def location(edition, number, item):
    page = next(span for last, span in (pair.split(":") for pair in PAGES[edition].split())
                if number <= int(last))
    appendix = " + K.1–K.2 pp.944–946" if edition and 22 <= number <= 25 else ""
    locator = 'T234.I ' + item[2] if edition and 149 <= number <= 151 else item[2]
    if not edition and 146 <= number <= 148:
        locator = 'T231.I ' + item[2]
    return f"§{item[0]} {locator} p{'p' if '–' in page else ''}.{page}{appendix}"


def nearest(side, other):
    if side == 0:
        key = other[0]
        if 160 <= key <= 215:
            table = ("signature field" if key < 170 else "T233" if key < 176
                     else "T234" if key < 207 else "T235")
            return f"§12.7.4.5 {table} pp.446–451"
        return MISSING[key]
    return OTHER[other[0]]


def generate(log):
    matrices = [dict(enumerate(read(BASE / name)[1:], 2)) for name in list(HASHES)[:2]]
    writer = {row[0]: row for row in read(BASE / "writer.tsv")[1:]}
    covered = [set(), set()]
    passed = re.findall(r"^test (\S+) \.\.\. ok$", log, re.M)
    if "test result: FAILED" in log or not re.search(r"test result: ok\. \d+ passed; 0 failed", log):
        raise ValueError("Expected complete successful cargo test log")
    reference = runpy.run_path(str(BASE / "check-writer.py"))["reference"]
    linked = {reference(t, test=True) for w in writer.values() for t in w[5].split() if t != "-"}
    if linked.difference(passed):
        raise ValueError(sorted(linked.difference(passed)))
    for topic in ("fields", "controls", "signatures", "actions"):
        for n, line in enumerate(read(HERE / (topic + ".tsv")), 1):
            old, new, category, reason, impact, evidence = line
            if category not in CATEGORIES or not all(line):
                raise ValueError(line)
            anchors, keys = [], set()
            for side, (matrix, src, dst) in enumerate(zip(matrices, (old, new), (new, old))):
                refs = []
                for number in ids(src):
                    item = matrix[number]
                    covered[side].add(number)
                    keys.update(item[4].split(","))
                    refs.append(location(side, number, item))
                anchors.append(" | ".join(refs) if refs else "No equivalent here · " + nearest(side, ids(dst)))
            yield record(f"{topic[0].upper()}{n:03}", topic, category, *anchors, reason, impact,
                         evidence, keys, writer, passed, old, new)
    for matrix, found in zip(matrices, covered):
        if matrix.keys() != found:
            raise ValueError(f"Unmapped rows {set(matrix) - found}")
    yield record("W001", "widgets", "Changed", "§12.5.2 T164.AP p.383",
                 "§12.5.2 T166.AP p.468 EC3",
                 "AP was generally optional. PDF 2.0 requires AP for widgets unless both pairs of opposite corner coordinates coincide. A single zero dimension does not suffice.",
                 "Keep normal appearances on both versions. NeedAppearances cannot replace AP.",
                 "probe.py resolves AP/N streams and state dictionaries in snapshot widgets. Gap for a targeted coincident-corners case.",
                 {"WG20"}, writer, passed, "-", "-")


# Manual case IDs are separate from runnable Rust test names.
CASES = {
    "F": [
        (12, "Combine static page content with two fields on different pages. Export just one, reimport and inspect the catalog, field tree and untouched value."),
        (26, "Compare a minimal form with one carrying the indicated form entry. Inspect the catalog and reopen after editing a field to exercise defaults and flags."),
        (55, "Use a nested field with two placements. Vary the indicated parent and child entries independently. Inspect effective names, inherited values, events and object references."),
        (80, "Edit a variable-text field with explicit and inherited defaults. Compare the saved normal stream, marked content, resource names and displayed text."),
        (123, "Compare a minimal rich-text field with one using the indicated construct. Inspect RV, DS and plain fallback, then compare rendering before and after an edit. Check the referenced grammar for syntax claims."),
    ],
    "C": [
        (9, "Inspect pushbutton and radio dictionaries. Exercise press, release and a second activation, then compare flags, values and appearances after saving."),
        (28, "Use two button placements. Vary state names, export values and field versus widget states separately. Inspect AP, AS, V and Opt before and after activation."),
        (46, "Set the indicated text flag on one of two otherwise equal controls. Compare accepted input, saved values, appearance and local export with the control."),
        (66, "Use a list and a combo with two labels sharing an export. Select one then multiple options where allowed. Compare V, I, TI and displayed labels after saving."),
    ],
    "S": [
        (14, "Inspect zero, one and two signature placements. For signer rules compare a blank field with a test-signed revision and check V, AP and validation separately."),
        (32, "Compare absent and explicit Lock entries. Apply an allowed and a disallowed change to separate signed copies and compare validator results."),
        (84, "Vary the indicated seed entry across omitted, advisory and required forms where defined. Inspect SV and compare a supporting handler with one lacking that capability."),
        (111, "Use test certificates matching and failing the selected criterion. Inspect Cert bytes and flags, then record candidate selection and signing decision for each case."),
    ],
    "A": [
        (37, "Use named fields, a group and an empty value. Compare action dictionaries and locally captured submissions with the relevant flag set and cleared."),
        (51, "Change sibling values, apply the selected import or reset action to one subtree and compare resulting values with defaults and the excluded sibling."),
        (58, "Resolve two page names, one for a visible page and one for a template. Inspect the name trees and compare lookup and instantiation."),
        (95, "Construct minimal local FDF files with and without the indicated entry or structure. Inspect bytes, import into disposable copies and compare parsed objects and event order."),
        (116, "Apply a minimal FDF change to a populated button and a text field. Inspect field and annotation flags, values and appearance resources before and after import."),
        (125, "Import a two-page FDF template fixture with distinct resources. Compare page resolution, field names and annotation placement."),
        (133, "Use paired hybrid fixtures with matching and conflicting packet data. Inspect XDP structure and compare fields, event counts and processor UI with XFA enabled and disabled."),
        (134, "Inspect a tagged static control and a widget. Compare structure roles and PrintField attributes for the two editions."),
    ],
    "W": [(1, "Compare positive-area, zero-width and coincident-corner widgets with and without AP. Check the two coordinate pairs separately.")],
}


def manual(uid, category):
    if category == "Editorial":
        return "Compare the cited passages and surrounding definitions. Check that the edit introduces no separate behavioral assertion."
    case = next(task for end, task in CASES[uid[0]] if int(uid[1:]) <= end)
    return case


def record(uid, topic, category, old, new, reason, impact, evidence, keys, writer, passed, a, b):
    words = set(re.findall(r"\w+", evidence))
    tests = sorted(t for t in passed if t.split("::")[-1].removesuffix("_snapshot") in words)
    unknown = {w for w in words if re.fullmatch(r"[a-z]\w*_\w+", w)
               and w != "order_data" and not any(t.endswith(("::" + w, "::" + w + "_snapshot")) for t in tests)}
    if unknown:
        raise ValueError(f"{uid} unresolved test names {unknown}")
    gap = "gap" in evidence.lower()
    probe = "probe.py" in evidence
    if not (tests or gap or probe):
        raise ValueError(f"{uid} has no test or explicit gap")
    status = ("Partial" if tests or probe else "Gap") if gap else "Linked"
    code = sorted({s for key in keys for s in writer[key][4].split() if s != "-"})
    return dict(id=uid, topic=topic, category=category, pdf17=old, pdf20=new,
                comparison=reason, krilla=impact, evidence=evidence, status=status,
                rust=" ".join(tests), writer=" ".join(sorted(keys)), code=" ".join(code),
                line17=a, line20=b, manual_case='M-' + uid, procedure=manual(uid, category))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("log", type=Path)
    parser.add_argument("--out", type=Path, default=ROOT / "output/pdf/acroform-delta")
    args = parser.parse_args()
    data = list(generate(args.log.read_text(encoding="utf-8")))
    from probe import probe
    probe()
    args.out.mkdir(parents=True, exist_ok=True)
    with (args.out / "delta.tsv").open("w", encoding="utf-8", newline="") as out:
        table = csv.DictWriter(out, fieldnames=data[0].keys(), delimiter="\t")
        table.writeheader()
        table.writerows(data)
    html = (HERE / "report.html").read_text(encoding="utf-8")
    payload = json.dumps(data, ensure_ascii=False).replace("<", "\\u003c")
    (args.out / "index.html").write_text(html.replace("/*DATA*/", payload), encoding="utf-8")
    for field in ("category", "status", "topic"):
        print(field, Counter(row[field] for row in data))
    print("Distinct directly cited Rust tests", len({t for r in data for t in r["rust"].split()}))
