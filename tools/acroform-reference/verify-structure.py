"""Check Krilla's generated PDF structures with pypdf. No PDF code is executed.

Run on trusted local test outputs only. These checks are independent of
Arlington. They do not change its results or implement a full ISO validator.
"""

import argparse
from collections import Counter
from pathlib import Path

from pypdf import PdfReader
from pypdf.generic import (
    ArrayObject, BooleanObject, ByteStringObject, ContentStream, DecodedStreamObject,
    DictionaryObject, IndirectObject, StreamObject, TextStringObject,
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_da(pdf, form, da, name):
    """Table 222 and §12.7.3.3. Resolve the editing font independently of /AP."""
    require(isinstance(da, (ByteStringObject, TextStringObject)), f"{name}: missing /DA")
    stream = DecodedStreamObject()
    stream.set_data(da.original_bytes)
    ops = ContentStream(stream, pdf).operations
    fonts = [args for args, op in ops if op == b"Tf"]
    require(len(fonts) == 1 and len(fonts[0]) == 2, f"{name}: invalid /DA Tf")
    font, size = fonts[0]
    require(size >= 0 and form["/DR"]["/Font"][font]["/Type"] == "/Font",
            f"{name}: unusable /DA editing font")
    require(sum(op == b"Tm" for _, op in ops) <= 1, f"{name}: repeated Tm")


def check_button(pdf, widget, flags, name):
    """Check all supplied state drawings, including the selected normal state."""
    normal = widget["/AP"]["/N"]
    single = isinstance(normal, StreamObject)
    push = flags & (1 << 16)
    if single:
        require(push and "/AS" not in widget, f"{name}: unexpected single-state drawing")
    else:
        require(widget["/AS"] in normal, f"{name}: /AS has no matching /AP /N")
        if not push:
            require("/Off" in normal and len(normal) == 2, f"{name}: incomplete toggle states")
    for mode in widget["/AP"]:
        entry = widget["/AP"][mode]
        if single:
            states = {"push": entry}
        else:
            require(not isinstance(entry, StreamObject) and entry.keys() == normal.keys(),
                    f"{name}: {mode} mismatches normal states")
            states = entry
        for state in states:
            stream = states[state]
            require(isinstance(stream, StreamObject) and stream["/Subtype"] == "/Form",
                    f"{name}: {mode} {state} is not a Form XObject")
            for args, op in ContentStream(stream, pdf).operations:
                if op in (b"BMC", b"BDC"):
                    require(args[0] != "/Tx", f"{name}: variable text in a button")


def templates(tree):
    """Hidden form pages live in the Templates name tree outside /Pages."""
    for child in tree.get("/Kids", []):
        yield from templates(child.get_object())
    entries = tree.get("/Names", [])
    require(len(entries) % 2 == 0, "odd number of template name entries")
    for ref in entries[1::2]:
        require(isinstance(ref, IndirectObject), "direct template dictionary")
        page = ref.get_object()
        require(page.get("/Type") == "/Template" and "/Parent" not in page
                and "/B" not in page, "invalid hidden page dictionary")
        yield page


def check(pdf):
    counts = Counter()
    root = pdf.trailer["/Root"]
    owners = [root]
    annots = {}
    pages = list(pdf.pages)
    if "/Names" in root and "/Templates" in root["/Names"]:
        visible = {page.indirect_reference for page in pages}
        for page in templates(root["/Names"]["/Templates"]):
            require(page.indirect_reference not in visible, "template in page tree")
            pages.append(page)
            counts["hidden templates"] += 1
    for page in pages:
        owners.append(page)
        for ref in page.get("/Annots", []):
            require(ref not in annots, "annotation assigned to multiple pages")
            annots[ref] = page.indirect_reference
            owners.append(ref.get_object())

    # Construct the complete name index before checking any action targets.
    fields = {}

    def visit(ref, prefix="", ft=None, flags=0, da=None):
        field = ref.get_object()
        part = field["/T"]
        name = prefix + part
        require(part and "." not in part and name not in fields, f"invalid field name {name}")
        fields[name] = 0
        ft = field.get("/FT", ft)
        flags = field.get("/Ff", flags)
        da = field.get("/DA", da)
        if ft in ("/Tx", "/Ch"):
            check_da(pdf, form, da, name)
            counts["variable dictionaries"] += 1
        widgets = []
        if field.get("/Subtype") == "/Widget":
            widgets.append(ref)
        else:
            owners.append(field)
        for child in field.get("/Kids", []):
            kid = child.get_object()
            require(kid.raw_get("/Parent") == ref, f"{name}: incorrect /Parent")
            if "/T" in kid:
                fields[name] += visit(child, name + ".", ft, flags, da)
            else:
                widgets.append(child)
        for widget_ref in widgets:
            widget = widget_ref.get_object()
            require(widget["/Subtype"] == "/Widget" and
                    widget.raw_get("/P") == annots[widget_ref], f"{name}: invalid widget link")
            if ft == "/Btn":
                check_button(pdf, widget, flags, name)
                counts["button widgets"] += 1
        fields[name] += len(widgets)
        return fields[name]

    if "/AcroForm" in root:
        form = root["/AcroForm"]
        if "/DA" in form:
            check_da(pdf, form, form["/DA"], "AcroForm")
        for ref in form["/Fields"]:
            visit(ref)

    def action(obj):
        obj = obj.get_object()
        if isinstance(obj, ArrayObject):
            for item in obj:
                action(item)
            return
        if obj["/S"] == "/Hide":
            # Table 210 permits fully qualified names, including periods.
            target = obj.raw_get("/T")
            targets = target.get_object()
            if not isinstance(targets, ArrayObject):
                targets = [target]
            require(targets, "empty /Hide targets")
            if "/H" in obj:
                require(isinstance(obj["/H"], BooleanObject), "invalid /Hide /H")
            for item in targets:
                value = item.get_object()
                if isinstance(value, TextStringObject):
                    require(fields.get(value), f"/Hide target {value!r} has no widgets")
                else:
                    require(isinstance(item, IndirectObject) and item in annots,
                            "unresolved /Hide annotation")
                counts["hide targets"] += 1
        if "/Next" in obj:
            action(obj["/Next"])

    for owner in owners:
        if "/AA" in owner:
            for key, ref in owner["/AA"].items():
                if owner is root:
                    require(key in ("/WC", "/WS", "/DS", "/WP", "/DP"),
                            f"unexpected catalog event {key}")
                    event = ref.get_object()
                    require(event["/S"] == "/JavaScript" and isinstance(
                        event["/JS"], (ByteStringObject, TextStringObject, StreamObject)),
                        f"{key}: expected a JavaScript action")
                    counts["catalog events"] += 1
                action(ref)
        for key in ("/A", "/OpenAction"):
            if key in owner and isinstance(owner[key], DictionaryObject):
                action(owner[key])
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    files = parser.parse_args().files
    totals = Counter()
    failures = 0
    for path in files:
        try:
            totals.update(check(PdfReader(path, strict=True)))
        except Exception as exc:
            print(f"{path}: {type(exc).__name__}: {exc}")
            failures += 1
    print(f"{len(files)} PDFs, {failures} failures", dict(totals))
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
