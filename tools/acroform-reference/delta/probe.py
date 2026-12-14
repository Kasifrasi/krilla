"""Additional structural checks on committed form snapshots. Requires pypdf."""
from collections import Counter
from pathlib import Path

from pypdf import PdfReader
from pypdf.generic import StreamObject


def check(condition, message):
    if not condition:
        raise ValueError(message)


def probe():
    directory = Path(__file__).resolve().parents[3] / "store/snapshots"
    counts = Counter()
    seen = set()
    for path in sorted(directory.glob("*.pdf")):
        if b"/AcroForm" not in path.read_bytes():
            continue
        doc = PdfReader(path)
        root = doc.trailer["/Root"]
        if "/AcroForm" not in root:
            continue
        form = root["/AcroForm"]
        check("/NeedAppearances" not in form, path)
        counts[doc.pdf_header + " forms"] += 1
        for page in doc.pages:
            for ref in page.get("/Annots", []):
                widget = ref.get_object()
                if widget["/Subtype"] != "/Widget":
                    continue
                counts[doc.pdf_header + " widgets"] += 1
                normal = widget["/AP"]["/N"]
                streams = [normal] if isinstance(normal, StreamObject) else list(normal.values())
                check(streams and all(isinstance(s.get_object(), StreamObject)
                                      and s.get_object()["/Subtype"] == "/Form"
                                      for s in streams), path)
                if path.stem == "forms_push_button":
                    field = widget
                    while True:
                        check("/V" not in field and "/DV" not in field, path)
                        if "/Parent" not in field:
                            break
                        field = field["/Parent"]
                    seen.add(path.stem)
                if path.stem == "forms_checkbox":
                    check(set(normal) == {"/Yes", "/Off"}, path)
                    seen.add(path.stem)
    check(seen == {"forms_push_button", "forms_checkbox"}, "missing control fixtures")
    print(dict(counts))


if __name__ == "__main__":
    probe()
