"""Saved-object checks plus independent, local FDF probes. No action is invoked."""
from pathlib import Path
import subprocess
import zlib
import re

from pypdf.generic import (
    ArrayObject, DictionaryObject, NameObject, NumberObject, TextStringObject,
)


def prepare(writer, edition):
    """Keep action examples under a private key with no event or activation path."""
    def obj(**entries):
        return DictionaryObject({NameObject("/" + k): v for k, v in entries.items()})

    def name(n):
        return NameObject("/" + n)

    def array(*items):
        return ArrayObject(items)

    def text(t):
        return TextStringObject(t)

    root = writer.root_object
    restricted = writer._add_object(obj(FT=name("Tx"), T=text("excluded"),
                                         Ff=NumberObject(4), V=text("local")))
    root[name("AcroForm")] = writer._add_object(obj(Fields=array(restricted)))
    tree = obj(Pages=obj(Names=array(text("Visible"), writer.pages[1].indirect_reference)))
    sheet = obj(Type=name("Template"), MediaBox=array(*map(NumberObject, (0, 0, 612, 792))),
                Resources=obj())
    tree[name("Templates")] = obj(Names=array(text("Sheet"), writer._add_object(sheet)))
    root[name("Names")] = tree
    url = "https://example.invalid/a%20b" + ("#ref" if edition == "2.0" else "")
    target = obj(Type=name("Filespec"), FS=name("URL"), F=text(url))
    corpus = obj()
    root[name("KrillaActionCases")] = writer._add_object(corpus)
    for label, flags in (
        ("All", 0), ("Exclude", 1), ("Empty", 2), ("Post", 4), ("Get", 12),
        ("Coordinates", 20), ("Xml", 32), ("Changes", 64), ("Markup", 128),
        ("Document", 256), ("Dates", 546), ("Author", 1152), ("Omit", 2048),
        ("Embed", 8192),
    ):
        action = obj(S=name("SubmitForm"), F=target)
        if flags:
            action[name("Flags")] = NumberObject(flags)
        if label == "Exclude":
            action[name("Fields")] = array(text("scope"))
        if label == "Empty":
            action[name("Fields")] = array(text("scope.first"), restricted, text("blank"))
        if label == "Post" and edition == "2.0":
            action[name("CharSet")] = text("utf-8")
        corpus[name(label)] = action
    corpus[name("Reset")] = obj(S=name("ResetForm"), Fields=array(text("scope.first"), restricted))
    corpus[name("ResetAll")] = obj(S=name("ResetForm"), Flags=NumberObject(1))
    corpus[name("ResetExcept")] = obj(S=name("ResetForm"), Fields=array(text("scope")), Flags=NumberObject(1))
    path = text("values.xfdf" if edition == "2.0" else "values.fdf")
    corpus[name("Import")] = obj(S=name("ImportData"), F=obj(Type=name("Filespec"), F=path, UF=path))


def verify(reader, edition, check):
    root = reader.root_object
    corpus = root["/KrillaActionCases"]
    fields = reader.get_fields()
    names = root["/Names"]
    shown = names["/Pages"]["/Names"]
    hidden = names["/Templates"]["/Names"]
    sheet = hidden[1].get_object()
    check("visible", [str(shown[0]), shown[1] == reader.pages[1].indirect_reference], ["Visible", True])
    check("hidden", [str(hidden[0]), hidden[1] not in [p.indirect_reference for p in reader.pages]],
          ["Sheet", True])
    check("type", str(sheet["/Type"]), "/Template")
    check("noParent", [key for key in ("/Parent", "/B") if key in sheet], [])
    check("subtypes", sorted(set(str(corpus[k]["/S"]) for k in corpus)),
          ["/ImportData", "/ResetForm", "/SubmitForm"])
    check("submit", str(corpus["/All"]["/S"]), "/SubmitForm")
    check("url", str(corpus["/Post"]["/F"]["/FS"]), "/URL")
    check("path", str(corpus["/Post"]["/F"]["/F"]),
          "https://example.invalid/a%20b" + ("#ref" if edition == "2.0" else ""))
    check("noFields", "/Fields" in corpus["/All"], False)
    check("noFlags", "/Flags" in corpus["/All"], False)
    check("charset", corpus["/Post"].get("/CharSet"), "utf-8" if edition == "2.0" else None)
    check("submitScope", list(corpus["/Exclude"]["/Fields"]), ["scope"])
    check("submitMask", all(isinstance(corpus[k].get("/Flags", 0), int)
                            and not (corpus[k].get("/Flags", 0) & ~0x2fff)
                            for k in corpus if corpus[k]["/S"] == "/SubmitForm"), True)
    for k, expected in (("Exclude", 1), ("Empty", 2), ("Post", 4), ("Get", 12),
                        ("Coordinates", 20), ("Xml", 32), ("Changes", 64), ("Markup", 128),
                        ("Document", 256), ("Dates", 546), ("Author", 1152), ("Omit", 2048),
                        ("Embed", 8192)):
        check("flags" + k, corpus["/" + k]["/Flags"], expected)
    for key in ("Empty", "Reset"):
        mixed = corpus["/" + key]["/Fields"]
        check("mixed" + key, [str(mixed[0]), mixed[1] in root["/AcroForm"]["/Fields"],
                              str(mixed[1].get_object()["/T"])], ["scope.first", True, "excluded"])
    check("noExport", corpus["/Empty"]["/Fields"][1].get_object()["/Ff"] & 4, 4)
    check("targets", all(str(k) in fields for k in ("scope", "scope.first", "excluded", "blank")), True)
    check("resetType", str(corpus["/Reset"]["/S"]), "/ResetForm")
    check("resetOmitted", "/Fields" in corpus["/ResetAll"], False)
    check("resetDefault", "/Flags" in corpus["/Reset"], False)
    check("resetExclude", [corpus["/ResetExcept"]["/Flags"], *corpus["/ResetExcept"]["/Fields"]],
          [1, "scope"])
    check("resetSaved", fields["scope.first"].get("/V"), "initial")
    check("resetBlank", "/V" not in fields["blank"], True)
    check("resetBlankDV", "/DV" in fields["blank"], False)
    check("importType", str(corpus["/Import"]["/S"]), "/ImportData")
    check("importFile", str(corpus["/Import"]["/F"]["/F"]),
          "values.xfdf" if edition == "2.0" else "values.fdf")

def _static_pdf(folder, edition):
    # ISO 32000-1 Table 348 and ISO 32000-2 Table 383. The printed checkbox
    # is page content linked to a tagged Form element, never a Widget.
    from pypdf import PdfWriter
    from pypdf.generic import BooleanObject, DecodedStreamObject

    def obj(**entries):
        return DictionaryObject({NameObject("/" + k): v for k, v in entries.items()})

    writer = PdfWriter()
    writer.pdf_header = "%PDF-" + edition
    page = writer.add_blank_page(612, 792)
    page[NameObject("/StructParents")] = NumberObject(0)
    content = DecodedStreamObject()
    content.set_data(b"/Form << /MCID 0 >> BDC\n40 730 16 16 re S\nEMC\n")
    page[NameObject("/Contents")] = writer._add_object(content)
    root = writer._add_object(obj(Type=NameObject("/StructTreeRoot")))
    document = writer._add_object(obj(Type=NameObject("/StructElem"), S=NameObject("/Document"), P=root))
    attr = obj(O=NameObject("/PrintField"), Role=NameObject("/cb"))
    form = writer._add_object(obj(Type=NameObject("/StructElem"), S=NameObject("/Form"),
                                  P=document, Pg=page.indirect_reference, K=NumberObject(0),
                                  Alt=TextStringObject("Empty checkbox"), A=attr))
    document.get_object()[NameObject("/K")] = form
    root.get_object()[NameObject("/K")] = document
    root.get_object()[NameObject("/ParentTree")] = writer._add_object(
        obj(Nums=ArrayObject([NumberObject(0), ArrayObject([form])])))
    writer.root_object[NameObject("/StructTreeRoot")] = root
    writer.root_object[NameObject("/MarkInfo")] = obj(Marked=BooleanObject(True))
    writer.write(folder / "static-check.pdf")


def _fdf(*objects):
    # Independent byte fixtures with no xref. PDFBox supplies the parser.
    body = b"".join(str(i).encode("ascii") + b" 0 obj\n" + obj + b"\nendobj\n"
                    for i, obj in enumerate(objects, 1))
    return b"%FDF-1.2\n" + body + b"trailer\n<< /Root 1 0 R >>\n%%EOF\n"


def _stream(body, attrs=b""):
    return (b"<< " + attrs + b" /Length " + str(len(body)).encode("ascii")
            + b" >>\nstream\n" + body + b"\nendstream")


def offline(folder, edition, check, jar):
    """No Acrobat file I/O. Exercise the independent PDFBox FDF implementation."""
    folder = Path(folder)
    _static_pdf(folder, edition)
    values = _fdf(
        b"""<< /FDF << /Fields [
        << /T (customer) /V (Ada) >>
        << /T (replace) /Ff 2 /SetFf 4 /ClrFf 2 /F 8 /SetF 16 /ClrF 8 >>
        << /T (bits) /SetFf 2 /SetF 8 >>
        << /T (clear) /SetFf 2 /ClrFf 3 /SetF 8 /ClrF 12 >>
        ] >> >>""")
    (folder / "values.fdf").write_bytes(values)
    (folder / "values.xfdf").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve">'
        '<fields><field name="customer"><value>Grace</value></field></fields></xfdf>\n',
        encoding="utf-8")
    (folder / "data.fdf").write_bytes(_fdf(
        b"""<< /Version /1.7 /FDF << /F (source.pdf) /ID [(orig) (edit)]
        /Status (accepted) /Target (formFrame)
        /EmbeddedFDFs [<< /Type /Filespec /F (values.fdf) /EF << /F 4 0 R >> >>]
        /Annots [<< /Type /Annot /Subtype /Text /Page 1 /Rect [20 20 40 40] /Contents (note) >>]
        /Fields [
        << /T (person) /Kids [<< /T (first) /V (Ada)
        /RV (<body xmlns="http://www.w3.org/1999/xhtml"><p>Ada</p></body>) >> 2 0 R] >>
        << /T (button) /A << /S /Named /N /NextPage >>
        /AA << /D << /S /Named /N /PrevPage >> >> /AP << /N 3 0 R /R 3 0 R /D 3 0 R >>
        /IF << /SW /B /S /P /A [0.25 0.75] /FB true >> >>
        << /T (choice) /Opt [(red) (green)] /V (green) >>
        << /T (image) /APRef << /N << /Name (Visible) >> >> >>
        ] >> >>""",
        b"<< /T (last) /V <FEFF004C00650065> >>",
        _stream(b"0 0 1 1 re f", b"/Type /XObject /Subtype /Form /BBox [0 0 1 1] /Resources << >>"),
        _stream(zlib.compress(values), b"/Type /EmbeddedFile /Filter /FlateDecode")))
    (folder / "pages.fdf").write_bytes(_fdf(
        b"""<< /FDF << /F (source.pdf) /Pages [<< /Info << >> /Templates [
        << /TRef << /Name (Sheet) >> /Fields [<< /T (quantity) /V (1) >>] >>
        << /TRef << /Name (Sheet) /F (other.pdf) >> /Rename false >>
        ] >>] >> >>"""))
    java = Path(__file__).with_name("FdfProbe.java")
    process = subprocess.run(
        ["java", "-Dpdfbox.fontcache=" + str(folder), "-cp", str(jar), str(java), str(folder)],
        capture_output=True, timeout=120)
    (folder / "fdf.log").write_bytes(process.stdout + process.stderr)
    if process.returncode:
        raise ValueError(f"PDFBox FDF probe failed. See {folder / 'fdf.log'}")
    observed = dict(line.split("\t", 1) for line in process.stdout.decode("ascii").splitlines())
    expected = {
        "activation": "Named", "mouseDown": "PrevPage", "staticVersion": edition,
        "staticNoForm": "true", "printField": "Form/PrintField/cb", "mcid": "true",
        "value": "Ada", "other": "unchanged", "xmlValue": "Grace", "xmlOther": "unchanged",
        "replaceField": "2", "replaceWidget": "8", "bitsField": "3", "bitsWidget": "12",
        "clearField": "0", "clearWidget": "0", "roundtrip": "Ada",
        "version": "1.7", "file": "source.pdf", "ids": "orig,edit", "root": "4",
        "status": "accepted", "noPages": "true", "target": "formFrame",
        "annotation": "note", "page": "1", "subtype": "Text", "group": "person",
        "children": "first,last", "plain": "Ada", "unicode": "Lee", "rich": "true",
        "states": "true", "scale": "B", "fit": "P", "alignment": "0.25,0.75",
        "bounds": "true", "options": "red,green", "appearancePage": "Visible",
        "embedded": "values.fdf", "pages": "1", "onlyPages": "true", "info": "true",
        "templateCount": "2", "sheet": "Sheet", "linked": "true", "templateField": "quantity",
        "renameDefault": "true", "renameFalse": "false", "external": "other.pdf",
    }
    for key, wanted in expected.items():
        check(key, observed.get(key), wanted)
    emitted = (folder / "roundtrip.fdf").read_bytes()
    check("header", emitted.splitlines()[0] == b"%FDF-1.2", True)
    check("end", emitted.rstrip().endswith(b"%%EOF"), True)
    check("trailer", emitted.count(b"trailer") == 1 and emitted.count(b"%%EOF") == 1, True)
    check("rootRef", bool(re.search(rb"/Root\s+\d+ 0 R", emitted)), True)
    numbers = re.findall(rb"(?m)^(\d+) (\d+) obj", emitted)
    check("idsUnique", bool(numbers) and len({n for n, _ in numbers}) == len(numbers)
          and all(gen == b"0" for _, gen in numbers), True)
    check("objects", b"/FDF" in emitted and b"/Fields" in emitted, True)
