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
        owner, _, item = name.rpartition("::")
        if owner:
            block = re.search(rf"(?ms)^impl {re.escape(owner)} \{{.*?^\}}", text)
            require(block, f"missing impl {token}")
            text = block[0]
        require(re.fullmatch(r"\w+", item), f"missing declaration name {token}")
        # A comment, use site or call is not a declaration. Fail on ambiguity.
        pattern = (r"(?m)^[ \t]*(?:pub(?:\([^)]*\))? +)?(?:const +)?"
                   rf"(?:fn|struct|type|mod|trait|enum|const) +{re.escape(item)}\b")
        require(len(re.findall(pattern, text)) == 1, f"missing or ambiguous {token}")
        return
    match = re.search(
        rf"(?m)^#\[(test|snapshot\([^\n]*\))\]\s*fn {re.escape(name)}\(", text
    )
    require(match, f"not a mapped test function: {token}")
    suffix = "_snapshot" if match[1].startswith("snapshot") else ""
    return path[:-3].replace("/", "::") + "::" + name + suffix


def read_map():
    ids, keys, tests = {}, set(), set()
    counts = Counter()
    rows = (HERE / "writer.tsv").read_text(encoding="utf-8").splitlines()
    require(rows[0].split("\t") == "id clause keys status implementation tests assessment".split(),
            "unexpected writer.tsv header")
    for number, line in enumerate(rows[1:], 2):
        fields = line.split("\t")
        require(len(fields) == 7 and all(f.strip() for f in fields), f"invalid row {number}")
        rule, clause, entries, state, files, cases, _ = fields
        require(rule not in ids and re.fullmatch(r"[A-Z]{2}\d{2}", rule), f"invalid ID {rule}")
        ids[rule] = (state, files, cases)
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
            raise ValueError(f"{rule} has no linked test")
    print(f"{len(ids)} assessments {dict(counts)}, {len(tests)} distinct test links")
    return keys, tests, ids


def check_edition(ids, version, path, digest):
    rows = (HERE / path).read_text(encoding="utf-8").splitlines()
    legacy = version == "1.7"
    columns = "pdf17 pdf20" if legacy else "clause page"
    require(rows[0].split("\t") ==
            (columns + " locator status writer requirement assessment").split(),
            f"unexpected {path} header")
    counts = Counter()
    seen, tables, clauses, inventory = set(), set(), set(), []
    for number, line in enumerate(rows[1:], 2):
        fields = line.split("\t")
        require(len(fields) == 7 and all(f.strip() for f in fields), f"{path} row {number}")
        clause, target, locator, state, links, _, _ = fields
        address = (clause, locator)
        require(address not in seen, f"duplicate requirement {address}")
        seen.add(address)
        clauses.add(clause)
        inventory.append(" ".join(fields[:3]))
        require(re.fullmatch(r"12\.7(?:\.\d+)+", clause), f"invalid clause {clause}")
        if legacy:
            require(re.fullmatch(r"12\.7(?:\.\d+)+(?: T\d+)?", target),
                    f"invalid cross-reference {target}")
        else:
            require(target.isdecimal() and 528 <= int(target) <= 567,
                    f"invalid EC3 page at {address}")
        if locator.startswith("T"):
            require(re.match(r"T\d{3}\.", locator), f"invalid table at {address}")
            table = int(locator[1:4])
            tables.add(table)
            if legacy and table not in {223, 224, 225}:
                expected = table + (6 if table <= 222 else 3)
                require(target.endswith(f" T{expected}"), f"check table pairing at {address}")
        require(state in {"yes", "partial", "reader", "omit", "gap", "check"},
                f"invalid status at {address}")
        counts[state] += 1
        rules = links.split(",")
        require(len(rules) == len(set(rules)) and set(rules) <= ids.keys(),
                f"invalid writer links {links} at {address}")
        if state in {"yes", "partial"}:
            require(any(ids[r][0] in {"yes", "partial"} and "-" not in ids[r][1:]
                        for r in rules), f"no implementation and test at {address}")
        elif state == "gap":
            require(any(ids[r][0] == "gap" for r in rules),
                    f"no explicit writer gap at {address}")
    expected_tables = range(218, 252) if legacy else range(224, 255)
    require(tables == set(expected_tables), f"check PDF {version} tables")
    # Guard against a missing condition even when its table still has other rows.
    actual = hashlib.sha256("\n".join(sorted(inventory)).encode()).hexdigest()
    require(actual == digest, f"review changed PDF {version} locator inventory: {actual}")
    print(f"PDF {version}: {len(clauses)} subclauses, {len(tables)} tables, "
          f"{len(seen)} provisions {dict(counts)}")
    return clauses


def check_requirements(ids):
    check_edition(ids, "1.7", "requirements.tsv",
                  "e4f0e7150443a6177449d6507e45000c63ecc69aa8a197f7ce5f6c4f38975016")
    clauses = check_edition(ids, "2.0", "requirements-2.0.tsv",
                            "f4bc052281a2f2978d6b2b3ae3d5c4f3b4b47369c10ffaabab29e4b6af74ed1e")
    for line in (HERE / "requirements.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        target = line.split("\t")[1].split()[0]
        require(target in clauses, f"unknown PDF 2.0 reference {target}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", type=Path, help="Local arlington-pdf-model checkout")
    parser.add_argument("--log", type=Path, help="Fresh, uncolored cargo test output")
    args = parser.parse_args()
    keys, tests, ids = read_map()
    check_requirements(ids)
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
