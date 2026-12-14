"""Check stored PDFs and retain the complete veraPDF reports for CI."""
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

STORE = Path("store/snapshots")
REPORTS = Path("verapdf-reports")


def validate(cli, name, files, negative=None):
    report = REPORTS / f"{name}.xml"
    args = [cli, "--format", "xml", "--loglevel", "0"]
    if negative:
        # Relaxed export drops the UA claim, so auto-detection cannot be used.
        args.extend(["-f", negative])
    with report.open("wb") as output:
        result = subprocess.run([*args, *sorted(files)], stdout=output)
    if result.returncode not in ([0, 1] if negative else [0]):
        raise RuntimeError(f"veraPDF exited with {result.returncode}, see {report}")

    pending = {path.resolve(): profile for path, profile in files.items()}
    for job in ET.parse(report).findall("./jobs/job"):
        path = Path(job.findtext("item/name")).resolve()
        expected = pending.pop(path)
        checks = job.findall("validationReport")
        if isinstance(expected, str):
            expected = (expected,)
        if not checks or (expected and sorted(c.get("profileName") for c in checks)
                          != sorted(p + " validation profile" for p in expected)):
            raise ValueError(f"{path.name} missing or unexpected profile, see {report}")
        for check in checks:
            if check.get("jobEndStatus") != "normal":
                raise ValueError(f"{path.name} validation aborted")
            if negative:
                failures = {(rule.get("clause"), rule.get("testNumber"))
                            for rule in check.findall("./details/rule[@status='failed']")}
                target = {
                    "wrong_parent": ("7.18.4", "1"),
                    "shared_parent": ("7.18.4", "2"),
                    "missing_widget_alt": ("7.18.1", "3"),
                    "wrong_parent_UA2": ("8.10.1", "1"),
                    "shared_parent_UA2": ("8.10.1", "2"),
                    "no_contents_UA2": ("8.10.2.3", "1"),
                    "widget_event_merged_UA2": ("8.10.2.3", "2"),
                    "widget_event_separate_UA2": ("8.10.2.3", "2"),
                    "merged_field_event_UA2": ("8.10.2.3", "2"),
                }[path.stem]
                if failures != {("5", "1"), target}:
                    raise ValueError(f"{path.name} unexpected rules {failures}")
            if check.get("isCompliant") != ("false" if negative else "true"):
                raise ValueError(f"{path.name} unexpected conformance, see {report}")
    if pending:
        raise ValueError(f"Missing validation results for {list(pending)}")
    print(f"{name} passed for {len(files)} PDFs")


def main(cli):
    REPORTS.mkdir(exist_ok=True)
    files = dict.fromkeys(Path("store").rglob("validate*.pdf"))
    if not files:
        raise ValueError("No validation fixtures found. Run tests with STORE=1.")
    for part, levels in [(1, "ab"), (2, "abu"), (3, "abu")]:
        for level in levels:
            files[STORE / f"automatic_A{part}_{level.upper()}.pdf"] = f"PDF/A-{part}{level}"
    files[STORE / "repeated_A2b.pdf"] = "PDF/A-2b"
    files[STORE / "repeated_UA1.pdf"] = "PDF/UA-1"
    files[STORE / "widget_pages_A4.pdf"] = "PDF/A-4"
    files[STORE / "widget_pages_separate_A4.pdf"] = "PDF/A-4"
    files[STORE / "long_scripts_A4.pdf"] = "PDF/A-4"
    files[STORE / "rich_text_A2b.pdf"] = "PDF/A-2b"
    files[STORE / "rich_text_A4.pdf"] = "PDF/A-4"
    files[STORE / "button_exports_A2b.pdf"] = "PDF/A-2b"
    files[STORE / "button_exports_A4.pdf"] = "PDF/A-4"
    files[STORE / "unsigned_signature_A4.pdf"] = "PDF/A-4"
    files[STORE / "seed_A4.pdf"] = "PDF/A-4"
    files[STORE / "button_icon_A4.pdf"] = "PDF/A-4"
    files[STORE / "full_drawing_A4.pdf"] = "PDF/A-4"
    files[STORE / "collection_A4.pdf"] = "PDF/A-4"
    for kind in ["truetype", "cff2"]:
        for weight in [400, 800]:
            files[STORE / f"instance_{kind}_{weight}_A4.pdf"] = "PDF/A-4"
    files[STORE / "grouped_choices_A4.pdf"] = "PDF/A-4"
    files[STORE / "input_formats_A4.pdf"] = "PDF/A-4"
    files[STORE / "inheritance_A4.pdf"] = "PDF/A-4"
    files[STORE / "mixed_scripts_A4.pdf"] = "PDF/A-4"
    files[STORE / "comb_password_A2b.pdf"] = "PDF/A-2b"
    files[STORE / "comb_password_A4.pdf"] = "PDF/A-4"
    for level in ["1b", "2b", "4"]:
        files[STORE / f"widget_style_A{level}.pdf"] = f"PDF/A-{level}"
    for level in ["4", "4e", "4f"]:
        for prefix in ["combined", "actions", "document_scripts"]:
            files[STORE / f"{prefix}_A{level.upper()}.pdf"] = f"PDF/A-{level}"
    for level in ["1b", "2b", "3b", "4", "4e", "4f"]:
        files[STORE / f"embedded_font_a{level}.pdf"] = f"PDF/A-{level}"
    for prefix in ["automatic", "automatic_button", "automatic_outside", "combined",
                   "document_scripts", "alt_widgets", "exempt_widgets"]:
        files[STORE / f"{prefix}_UA1.pdf"] = "PDF/UA-1"
    # Check the profile names even if XMP auto-detection changes.
    files[STORE / "validate_ua2_profile.pdf"] = "PDF/UA-2 + Tagged PDF"
    files[STORE / "validate_ua2_archival.pdf"] = ("PDF/A-4", "PDF/UA-2 + Tagged PDF")
    validate(cli, "conformance", files)
    validate(cli, "invalid-structure", {
        STORE / "wrong_parent.pdf": "PDF/UA-1",
        STORE / "shared_parent.pdf": "PDF/UA-1",
        STORE / "missing_widget_alt.pdf": "PDF/UA-1",
    }, negative="ua1")
    validate_ua2(cli)


def validate_ua2(cli):
    profile = "PDF/UA-2 + Tagged PDF"
    files = {STORE / f"{prefix}_UA2.pdf": profile for prefix in [
        "label", "contents", "actions_merged", "actions_separate",
        "separate_field_event", "repeated",
    ]}
    files[STORE / "combined_A4_UA2.pdf"] = ("PDF/A-4", profile)
    # The relaxed document must retain PDF/A-4 and drop only PDF/UA-2.
    files[STORE / "no_contents_UA2.pdf"] = "PDF/A-4"
    validate(cli, "ua2-conformance", files)
    validate(cli, "ua2-invalid-structure", {
        STORE / f"{prefix}_UA2.pdf": profile for prefix in [
            "wrong_parent", "shared_parent", "no_contents", "widget_event_merged",
            "widget_event_separate", "merged_field_event",
        ]
    }, negative="ua2")


if __name__ == "__main__":
    main(sys.argv[1])
