"""Run independent checks on fresh synthetic fixtures. Retain every failure."""
import argparse
import concurrent.futures
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

TOOLS = Path(__file__).resolve().parents[1]
ROOT = TOOLS.parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("jar", type=Path)
parser.add_argument("run", type=Path, help="roundtrip.ps1 output")
parser.add_argument("--vera", type=Path, required=True)
parser.add_argument("--capture", type=Path, required=True, help="Complete edition suite directory")
args = parser.parse_args()
out = Path(tempfile.mkdtemp(dir=ROOT / "target", prefix="viewer-suite-"))
print(out, flush=True)
shutil.copytree(args.capture / "capture", out / "store")
for name in ("mixed_choice", "repeated_choice"):
    shutil.copyfile(args.run / (name + ".pdf"), out / (name + ".pdf"))
snap = Path("store/snapshots")
results = {}

def run(name, *cmd):
    with (out / (name + ".log")).open("wb") as stream:
        try:
            rc = subprocess.run(cmd, cwd=out, stdout=stream, stderr=subprocess.STDOUT,
                                timeout=180).returncode
        except (OSError, subprocess.TimeoutExpired) as exc:
            stream.write(str(exc).encode())
            rc = -1
    results[name] = rc
    print(name, rc, flush=True)

def browser(case):
    name, *options = case.split()
    run(case.replace(" ", "_").replace("/", "_"), "node", TOOLS / ("verify-"+name+".cjs"), *options)

def files(pattern):
    return [p.relative_to(out) for p in sorted((out / snap).glob(pattern))]

def verify(name, cls, *params):
    run(name, "java", "-Dpdfbox.fontcache="+str(out), "-cp", args.jar.resolve(),
        TOOLS / (cls+".java"), *params)

cases = ["keyboard store/snapshots", "pdfjs", "firefox", "mixed-choice --keep-saved",
         "mixed-choice --grouped", "numeric", "numeric --check-rejection",
         "reset --keep-saved", "selection --keep-saved", "selection --check-initial",
         "formats saved", "formats focused", "formats keyboard"]
with concurrent.futures.ThreadPoolExecutor(2) as pool:
    tasks = [pool.submit(browser, c) for c in cases]
    run("writer", sys.executable, TOOLS / "check-writer.py", "--log", (args.capture / "rust.log").resolve())
    run("structure", sys.executable, TOOLS / "verify-structure.py", *files("*.pdf"))
    run("vera", sys.executable, ROOT / ".github/validate_pdfs.py", args.vera.resolve())
    for case in ("choices", "repeated", "partial"):
        run("pdfium-"+case, sys.executable, TOOLS / "verify-pdfium.py", case,
            snap / "styled_choices.pdf" if case == "choices" else "repeated_choice.pdf", case)
    for task in tasks:
        task.result()

for name in ("actions","actions_A4","actions_A4E","actions_A4F","mixed_appearances",
             "forms_auto_text","document_scripts","document_scripts_A4",
             "document_scripts_A4F","document_scripts_A4E"):
    mode = "verify-document" if name.startswith("document") else {
        "mixed_appearances":"verify-mixed","forms_auto_text":"verify-auto"}.get(name,"verify")
    verify(name,"AcroFormReference",mode,snap/(name+".pdf"))
verify("owners","VerifyActionOwners",snap/"forms_button_actions.pdf",snap/"actions.pdf",
       *files("actions_A4*.pdf"),*files("trigger_*.pdf"),snap/"widget_events.pdf",snap/"nested_actions.pdf")
verify("streams","VerifyScriptStreams",*files("long_scripts*.pdf"))
verify("comb","VerifyComb",snap/"auto_comb_password.pdf")
verify("styles","VerifyStyles",snap/"styled_auto.pdf")
verify("indices","VerifyChoiceIndices","initial",*files("selection*.pdf"))
verify("indices-edited","VerifyChoiceIndices","edited",*out.glob("krilla-selection-*/*.saved.pdf"))
verify("labels","VerifyRepeatedChoice","currency","13","EUR","EUR","repeated_choice.pdf")
verify("calculations","VerifyCalculations","mixed_choice.pdf",*out.glob("krilla-mixed-*/mixed_choice.saved.pdf"),
       snap/"numeric_actions.pdf","numeric_actions.saved.pdf")
for name in ("reset_controls","reset_controls_separate"):
    verify(name,"VerifyCalculations","--reset",snap/(name+".pdf"),*out.glob("krilla-reset-*/"+name+".saved.pdf"))
for name in ("saved","focused","keyboard"):
    clock = "23:59" if name == "saved" else "00:00"
    verify("check-"+name,"VerifyFormats","input_formats."+name+".pdf",
           "0.125","12.50%","2028-02-29","2028-02-29",clock,clock)
(out/"results.json").write_text(json.dumps(results,indent=2,sort_keys=True),encoding="utf-8")
sys.exit(int(any(results.values())))
