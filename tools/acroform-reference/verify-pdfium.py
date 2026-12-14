"""Offline behavior checks for trusted synthetic Krilla fixtures only."""

import argparse
import hashlib
from pathlib import Path

import pypdfium2 as pdfium
from pypdf import PdfReader, PdfWriter
from pypdf.generic import ArrayObject, NameObject, NumberObject, TextStringObject
from pypdfium2 import raw as api


def widgets(path, name):
    """Page and annotation indices, in document order, for these fixtures."""
    for i, page in enumerate(PdfReader(path).pages):
        for j, ref in enumerate(page["/Annots"]):
            widget = ref.get_object()
            field = widget["/Parent"] if "/Parent" in widget else widget
            if field["/T"] == name:
                yield i, j, widget


def edit(source, dest, name, index, value, partial=False):
    """Commit a combo selection or type a free value through PDFium."""
    i, j, _ = list(widgets(source, name))[index]
    with pdfium.PdfDocument(source) as doc:
        doc.init_forms()
        env = doc.formenv
        # Keep these handles alive until after saving. Without them, the
        # editor may leave stale normal appearances on the other pages.
        pages = {k: doc[k] for k in range(len(doc)) if not partial or k == i}
        page = pages[i]
        annot = api.FPDFPage_GetAnnot(page, j)
        if not annot:
            raise RuntimeError("Cannot load widget")
        try:
            if not api.FORM_SetFocusedAnnot(env, annot):
                raise RuntimeError("Cannot focus widget")
            if isinstance(value, int):
                if not api.FORM_SetIndexSelected(env, page, value, True):
                    raise RuntimeError("Cannot select option")
            else:
                if not api.FORM_SelectAllText(env, page):
                    raise RuntimeError("Cannot select text")
                for ch in value:
                    if not api.FORM_OnChar(env, page, ord(ch), 0):
                        raise RuntimeError("Cannot enter text")
            if not api.FORM_ForceToKillFocus(env):
                raise RuntimeError("Cannot commit change")
            doc.save(dest)
        finally:
            api.FPDFPage_CloseAnnot(annot)
            for handle in pages.values():
                handle.close()


def choices(source, out):
    # The mutation changes data without regenerating /AP. Inspect semantic
    # selection only. Changing a header is not a PDF conformance conversion.
    reader = PdfReader(source)
    i, j, original = next(widgets(source, "selected"))
    assert original["/V"] == "de" and "/I" not in original
    assert original["/Opt"][1] == ["de", "Germany"]
    for version in ["1.4", "1.7", "2.0"]:
        for case, value, expected in [
            ("export", "de", [1]),
            ("label", "Germany", []),
            ("stale", "de", [1]),
            ("duplicate", "de", [2]),
        ]:
            writer = PdfWriter(clone_from=reader)
            writer.pdf_header = "%PDF-" + version
            field = writer.pages[i]["/Annots"][j].get_object()
            field[NameObject("/Ff")] = NumberObject(1 << 17)  # Non-editable combo
            field[NameObject("/V")] = TextStringObject(value)
            if case in ("stale", "duplicate"):
                field[NameObject("/I")] = ArrayObject([NumberObject(2)])
            if case == "duplicate":
                field["/Opt"][2] = ArrayObject(
                    [TextStringObject("de"), TextStringObject("Deutschland")]
                )
            path = out / f"{version}-{case}.pdf"
            writer.write(path)
            with pdfium.PdfDocument(path) as doc:
                doc.init_forms()
                page = doc[i]
                annot = api.FPDFPage_GetAnnot(page, j)
                if not annot:
                    raise RuntimeError("Cannot load choice")
                try:
                    count = api.FPDFAnnot_GetOptionCount(doc.formenv, annot)
                    assert count == 3
                    selected = [
                        n for n in range(count)
                        if api.FPDFAnnot_IsOptionSelected(doc.formenv, annot, n)
                    ]
                    assert selected == expected, (path, selected)
                finally:
                    api.FPDFPage_CloseAnnot(annot)
                    page.close()
            if case == "export":
                dest = out / f"{version}-edited.pdf"
                edit(path, dest, "selected", 0, 0)
                saved = PdfReader(dest)
                child = saved.pages[i]["/Annots"][j].get_object()
                assert child["/V"] == "ca" and child["/DV"] == "us"
                assert child.get("/I", [0]) == [0]
                print(version, "selected ca, saved header", saved.pdf_header)
        print(version, "choice selection checks passed")


def printed_currency(path):
    # The synthetic fixture has equal-sized, unrotated widgets on an integer
    # grid. Compare print-optimized bitmaps only within a single run.
    with pdfium.PdfDocument(path) as doc:
        doc.init_forms()
        pages = {}
        for i, _, widget in widgets(path, "currency"):
            assert widget["/F"] & 4
            if i not in pages:
                page = doc[i]
                bitmap = page.render(scale=2, draw_annots=True, optimize_mode="print")
                pages[i] = bitmap.to_pil().copy()
                bitmap.close()
                page.close()
            image = pages[i]
            x0, y0, x1, y1 = [round(2 * x) for x in widget["/Rect"]]
            crop = image.crop((x0, image.height - y1, x1, image.height - y0))
            assert any(lo < hi for lo, hi in crop.convert("RGB").getextrema())
            yield hashlib.sha256(crop.tobytes()).digest()


def repeated(source, out, partial):
    before = list(printed_currency(source))
    assert len(before) == 13 and len(set(before)) == 1
    assert PdfReader(source).get_fields()["currency"]["/V"] == "EUR"
    failures = []
    references = set(before)
    for value, action in [("MZN", 1), ("GBP", "GBP")]:
        for position, index in [("first", 0), ("last", -1)]:
            dest = out / f"{position}-{value}.pdf"
            edit(source, dest, "currency", index, action, partial)
            field = PdfReader(dest).get_fields()["currency"]
            assert field["/V"] == value and len(field["/Kids"]) == 13
            after = list(printed_currency(dest))
            changed = sum(a != b for a, b in zip(after, before, strict=True))
            print(dest, changed, "of 13 printed widgets changed")
            references.add(after[index])
            if changed != 13 or len(set(after)) != 1:
                failures.append(dest.name)
    assert not failures, ("inconsistent printed currency", failures)
    assert len(references) == 3, "the three currencies must render differently"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["choices", "repeated", "partial"])
    parser.add_argument("source", type=Path)
    parser.add_argument("out", type=Path, help="new directory for generated files")
    args = parser.parse_args()
    args.out.mkdir()
    print("PDFium", pdfium.PDFIUM_INFO, "pypdfium2", pdfium.PYPDFIUM_INFO)
    if args.case == "choices":
        choices(args.source, args.out)
    else:
        repeated(args.source, args.out, args.case == "partial")
