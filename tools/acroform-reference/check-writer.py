"""Audit the writer map and optionally match it to Arlington and a Rust test run."""

import argparse
import hashlib
import re
from collections import Counter
from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
# The reviewed union, including omissions. Guard offline runs against lost keys.
KEYS_SHA256 = "ac2514ab545cf1e5ecc69dd6fb6e3069ce2a842e5234500761327e0b63e5c074"
# Only these links belong to the inventory in otherwise unrelated dictionaries.
LINKS = {
    "Catalog": {"AA", "AcroForm", "Names", "OpenAction", "Requirements"},
    "PageObject": {"AA"},
    "Name": {"JavaScript", "Pages", "Templates"},
}
TABLES = """
InteractiveForm Field FieldTx FieldChoice FieldBtnCheckbox FieldBtnPush FieldBtnRadio
FieldSig ArrayOfFields ArrayOfFieldChoiceOpt AnnotWidget Appearance AppearanceSubDict
AppearanceCharacteristics IconFit BorderStyle AddActionFormField AddActionWidgetAnnotation
AddActionPageObject AddActionCatalog ActionResetForm ActionSubmitForm ActionImportData
ActionHide ActionECMAScript ArrayOfActions ArrayOfFieldID ArrayOfActionHideAnnots
SigFieldLock SigFieldSeedValue CertSeedValue TimeStampDict MDPDict SubjectDN
ArrayOfDigestMethod ArrayOfSubjectDN ArrayOfSignatureSubFilterNames
RequirementsAcroFormInteract RequirementsEnableJavaScripts RequirementsHandler
ArrayOfRequirements ArrayOfRequirementsHandlers
""".split()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def model_keys(root, version):
    keys = set()
    for table in [*TABLES, *LINKS]:
        if version == "1.7" and table == "RequirementsAcroFormInteract":
            continue
        path = root / "tsv" / version / f"{table}.tsv"
        lines = path.read_text(encoding="utf-8-sig").splitlines()
        require(lines[0].startswith("Key\t"), f"unexpected header in {path}")
        names = {line.split("\t")[0] for line in lines[1:] if line}
        if table in LINKS:
            require(LINKS[table] <= names, f"{path} lacks {LINKS[table] - names}")
            names = LINKS[table]
        keys.update(f"{table}.{key}" for key in names)
    print(f"Arlington {version}: {len(keys)} object/key pairs")
    return keys


@lru_cache(None)
def source(path):
    return path.read_text(encoding="utf-8")


def reference(token, test=False):
    path, _, name = token.partition("#")
    require(re.fullmatch(r"[a-z0-9_/]+\.rs", path) and not path.startswith("/"),
            f"invalid source path {path}")
    text = source(ROOT / ("tests/src" if test else "crates/krilla/src") / path)
    if not test:
        if name:
            require(re.search(rf"\b{re.escape(name)}\b", text), f"missing symbol {token}")
        return
    match = re.search(
        rf"(?m)^#\[(test|snapshot\([^\n]*\))\]\s*fn {re.escape(name)}\(", text
    )
    require(match, f"not a mapped test function: {token}")
    suffix = "_snapshot" if match[1].startswith("snapshot") else ""
    return path[:-3].replace("/", "::") + "::" + name + suffix


def read_map():
    ids, keys, tests = set(), set(), set()
    counts = Counter()
    rows = (HERE / "writer.tsv").read_text(encoding="utf-8").splitlines()
    require(rows[0].split("\t") == "id clause keys status implementation tests assessment".split(),
            "unexpected writer.tsv header")
    for number, line in enumerate(rows[1:], 2):
        fields = line.split("\t")
        require(len(fields) == 7 and all(f.strip() for f in fields), f"invalid row {number}")
        rule, clause, entries, state, files, cases, _ = fields
        require(rule not in ids and re.fullmatch(r"[A-Z]{2}\d{2}", rule), f"invalid ID {rule}")
        ids.add(rule)
        require(re.fullmatch(r"[0-9.]+(/[0-9.]+)?", clause), f"{rule} invalid clause")
        require(state in {"yes", "partial", "gap", "omit", "check"}, f"{rule} invalid state")
        counts[state] += 1
        if entries != "-":
            for entry in entries.split():
                table, names = entry.split(".", 1)
                keys.update(f"{table}.{key}" for key in names.split(","))
        if files != "-":
            for token in files.split():
                reference(token)
        if cases != "-":
            for token in cases.split():
                tests.add(reference(token, test=True))
        elif state in {"yes", "partial"}:
            print(f"{rule} has no linked test")
    print(f"{len(ids)} assessments {dict(counts)}, {len(tests)} distinct test links")
    return keys, tests


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", type=Path, help="Local arlington-pdf-model checkout")
    parser.add_argument("--log", type=Path, help="Fresh, uncolored cargo test output")
    args = parser.parse_args()
    keys, tests = read_map()
    if args.model:
        expected = model_keys(args.model, "1.7") | model_keys(args.model, "2.0")
        require(keys == expected,
                f"unmapped {sorted(expected - keys)}, unknown {sorted(keys - expected)}")
    digest = hashlib.sha256("\n".join(sorted(keys)).encode()).hexdigest()
    require(digest == KEYS_SHA256, f"review changed object/key inventory: {digest}")
    print(f"{len(keys)} distinct object/key pairs including gaps and exclusions")
    if args.log:
        log = args.log.read_text(encoding="utf-8")
        require("test result: FAILED" not in log, "failed suite in log")
        passed = set(re.findall(r"(?m)^test (\S+) \.\.\. ok$", log))
        require(tests <= passed, f"no passing result for {sorted(tests - passed)}")
        print(f"All {len(tests)} linked tests passed in this log")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as exc:
        raise SystemExit(str(exc))
