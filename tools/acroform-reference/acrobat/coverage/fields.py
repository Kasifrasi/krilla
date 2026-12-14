"""Independent COS checks on Acrobat's saved field example."""
import re
import subprocess
from pathlib import Path
from xml.etree import ElementTree as ET

from pypdf.generic import (ContentStream, DecodedStreamObject, IndirectObject,
                           NameObject, NumberObject, StreamObject, TextStringObject)


def prepare(writer, edition):
    # A static box deliberately lives outside all interactive widget rectangles.
    content = DecodedStreamObject()
    content.set_data(b"q 0 0 0 RG 300 650 60 15 re S Q\n")
    writer.pages[0][NameObject("/Contents")] = writer._add_object(content)


def verify(reader, edition, check):
    form = reader.root_object["/AcroForm"]
    tree = {}
    refs = []
    parents = []

    def walk(ref, prefix, parent):
        fields = ref.get_object()
        name = ".".join(filter(None, (prefix, fields["/T"])))
        tree[name] = fields
        refs.append(isinstance(ref, IndirectObject))
        actual = fields.get("/Parent")
        parents.append(actual == parent)
        for kid in fields.get("/Kids", []):
            child = kid.get_object()
            if "/T" in child:
                walk(kid, name, ref)
            else:
                refs.append(isinstance(kid, IndirectObject))
                parents.append(child.get("/Parent") == ref)

    roots = form["/Fields"]
    for root in roots:
        walk(root, "", None)

    def effective(name, key, default=None):
        field = tree[name]
        while True:
            if key in field:
                return field[key]
            if "/Parent" not in field:
                return form.get(key, default)
            field = field["/Parent"]

    def normal(name):
        return tree[name]["/AP"]["/N"]

    def ops(name):
        return ContentStream(normal(name), reader).operations

    def text(name):
        return "".join(str(args[0]) for args, op in ops(name) if op == b"Tj")

    def tokens(program):
        stream = DecodedStreamObject()
        stream.set_data(program.original_bytes)
        return ContentStream(stream, reader).operations

    def style(name):
        return ET.fromstring(tree[name]["/RV"])

    def css(name):
        return ";".join(n.attrib.get("style", "") for n in style(name).iter()).lower().replace(" ", "")

    page = reader.pages[0]
    content = page.get_contents()
    check("static-box", bool(content is not None and any(op == b"re" and list(args) == [300,650,60,15]
                                            for args,op in content.operations)), True)
    check("catalog", "/AcroForm" in reader.root_object and "/Fields" in form, True)
    check("roots-only", all("/Parent" not in obj.get_object() for obj in roots), True)
    check("indirect", all(refs), True)
    check("parents", all(parents), True)
    check("group-kids", sorted(str(k.get_object()["/T"]) for k in tree["order.ship"]["/Kids"]),
          ["city", "name"])
    check("partial-name", any("." in o["/T"] for o in tree.values()), False)
    check("shared-name", tree["order.ship.name"]["/T"], "name")
    widgets = [k.get_object() for k in tree["order.ship.name"]["/Kids"]]
    check("two-widgets", len(widgets), 2)
    check("widget-types", [str(w.get("/Subtype")) for w in widgets], ["/Widget", "/Widget"])
    check("widget-names", ["/T" in w for w in widgets], [False,False])
    check("widget-pages", sorted(w["/P"].indirect_reference.idnum for w in widgets),
          sorted(p.indirect_reference.idnum for p in reader.pages))
    check("one-merged", tree["left"].get("/Subtype") == "/Widget" and "/Kids" not in tree["left"], True)
    check("left-object", tree["left"].indirect_reference in page["/Annots"], True)
    check("one-form", normal("left").get("/Subtype") == "/Form" and
          normal("left").indirect_reference != form.indirect_reference, True)
    check("redraw", bool(form["/NeedAppearances"]) if "/NeedAppearances" in form else False, False)
    # Producer discrepancy, not an expected ISO result. Always use two
    # positive dimensions and exclude invisible, hidden and NoView widgets.
    missing = []
    for sheet in reader.pages:
        for ref in sheet["/Annots"]:
            w = ref.get_object()
            if w.get("/Subtype") != "/Widget" or int(w.get("/F", 0)) & 35:
                continue
            x0, y0, x1, y1 = w["/Rect"]
            if x1 > x0 and y1 > y0 and ("/AP" not in w or "/N" not in w["/AP"]):
                missing.append(w.get("/T", "(unnamed)"))
    if edition == "2.0":
        redraw = bool(form["/NeedAppearances"]) if "/NeedAppearances" in form else False
        check("incomplete", sorted(missing) if not redraw else [], [])
    check("no-xfa", "/XFA" in form, False)
    check("signature-mask", form.get("/SigFlags", 0), 1)
    check("unsigned", tree["unsigned"].get("/FT") == "/Sig" and "/V" not in tree["unsigned"], True)
    check("order-indirect", all(isinstance(item, IndirectObject) for item in form["/CO"]), True)
    check("calc-order", [str(item.get_object()["/T"]) for item in form["/CO"]], ["subtotal", "grand"])
    check("ui-label", tree["contact"].get("/TU"), "Contact label")
    check("mapping", tree["contact"].get("/TM"), "export_contact")
    check("common-flags", tree["restrictions"].get("/Ff"), 3)
    check("default-flags", effective("invoice.name", "/Ff",0), 0)
    check("check-value", isinstance(tree["consent"]["/V"], NameObject), True)
    check("check-state", tree["consent"]["/V"] == tree["consent"]["/AS"], True)
    check("text-pair", [tree["invoice.name"][k] for k in ("/V","/DV")], ["Outside","Out"])
    check("choice-value", tree["places"].get("/V"), "DE")
    check("choice-plain", "/RV" not in tree["places"] and not (tree["places"].get("/Ff",0) & 1 << 25), True)
    check("field-events", sorted(tree["trigger"]["/AA"].keys()), ["/D","/V"])
    check("no-actions", "/AA" in tree["invoice.name"], False)
    check("types", [effective(k,"/FT") for k in ("left","unsigned","places","consent")],
          ["/Tx","/Sig","/Ch","/Btn"])
    default = form["/DA"]
    check("form-da", isinstance(default, TextStringObject) and
          default.original_bytes.decode("ascii") == str(default), True)
    fonts = form["/DR"]["/Font"]
    check("form-dr", "/Helv" in fonts and fonts["/Helv"].get("/Type") == "/Font", True)
    check("form-q", form.get("/Q", 0), 0)
    names = ("left", "middle", "right", "thin", "wide")
    quadding = [effective(n, "/Q", 0) for n in names[:3]]
    check("quadding", quadding, [0, 1, 2])
    check("effective-da", "/DA" not in tree["middle"] and effective("middle", "/DA") == default, True)
    programs = [tokens(effective(n, "/DA")) for n in names]
    # The fixture requests only a typeface, its size and black fill.
    check("operators", all([op for _, op in program] == [b"Tf", b"g"] for program in programs), True)
    check("matrix-count", all(sum(op == b"Tm" for _, op in d) <= 1 for d in programs), True)
    sizes = [d[0][0] for d in programs]
    check("tf-operands", all(len(pair) == 2 and isinstance(pair[0], NameObject)
                             and isinstance(pair[1], (float, int)) for pair in sizes), True)
    check("tf-sizes", [pair[1] for pair in sizes], [12, 0, 12, 0, 0])
    check("tf-resources", all(pair[0] in fonts for pair in sizes), True)
    check("font-identity", all(normal(n)["/Resources"]["/Font"].raw_get("/Helv")
                               == fonts.raw_get("/Helv") for n in names), True)
    check("normal-types", all(isinstance(normal(n), StreamObject)
                               and normal(n).get("/Subtype") == "/Form" for n in names), True)
    check("form-type", all(normal(n).get("/FormType", 1) == 1 and
                           normal(n).get("/Matrix", [1,0,0,1,0,0]) == [1,0,0,1,0,0] for n in names), True)
    for n in names:
        x, y, x1, y1 = tree[n]["/Rect"]
        check("bbox-" + n, list(normal(n)["/BBox"]), [0, 0, x1 - x, y1 - y])
    check("edited-text", text("left"), "Updated")
    check("drawn-value", all(text(n) == tree[n]["/V"] for n in names), True)
    operators = [op for _, op in ops("left")]
    check("marked", ops("left")[0] == (["/Tx"], b"BMC") and operators[-1] == b"EMC", True)
    check("placement", operators.index(b"Tf") < operators.index(b"Td") < operators.index(b"Tj"), True)

    def drawn_size(name):
        return next(args[1] for args, op in ops(name) if op == b"Tf")

    check("auto-drawn", 0 < drawn_size("thin") < drawn_size("wide"), True)
    check("explicit-drawn", drawn_size("left"), 12)
    check("new-rich", text("rich"), "BoldItalic")
    check("old-erased", b"Old" in normal("rich").get_data(), False)
    check("rich-flag", tree["rich"]["/Ff"] & (1 << 25), 1 << 25)
    check("rich-storage", isinstance(tree["rich"]["/RV"], TextStringObject), True)
    check("rich-default", "11.0pt" in tree["styled"]["/DS"], True)
    check("rich-da", tokens(effective("styled","/DA"))[0][0][1], 11)
    check("rich-plain", tree["rich"]["/V"], "BoldItalic")
    check("rich-override", drawn_size("styled"), 14)
    xhtml = "{http://www.w3.org/1999/xhtml}"
    xfa = "{http://www.xfa.org/schema/xfa-data/1.0/}"
    body = style("rich")
    check("body", body.tag, xhtml + "body")
    check("paragraph", "".join(style("paragraphs").find(xhtml + "p").itertext()), "First\rSecond")
    spans = list(body.iter(xhtml + "span"))
    check("span-text", [node.text for node in spans], ["Bold","Italic"])
    check("span-bold", "font-weight:bold" in spans[0].attrib["style"], True)
    check("span-italic", "font-style:italic" in spans[1].attrib["style"], True)
    check("xfa-namespace", xfa + "spec" in body.attrib, True)
    check("producer", bool(re.fullmatch(r"Acrobat:\d+(?:\.\d+)+", body.attrib.get(xfa+"APIVersion", ""))), True)
    # Acrobat fingerprints, NOT normative expectations or XFA grammar validation.
    check("observed-spec", body.attrib.get(xfa + "spec"), "2.0.2")
    check("observed-type-absent", xfa + "contentType" not in body.attrib, True)
    check("rich-family", "font-family:helvetica,sans-serif" in css("styled"), True)
    check("rich-shorthand", "font: Helvetica,sans-serif" in tree["styled"]["/DS"], True)
    check("rich-align", "text-align:right" in css("styled"), True)
    check("rich-size", "font-size:14.0pt" in css("styled"), True)
    check("rich-color", "color:#0000ff" in css("styled"), True)
    check("rich-rgb", any(op == b"rg" and a == [0,0,1] for a,op in ops("styled")), True)
    check("rich-width", "font-stretch:condensed" in css("stretch"), True)
    check("rich-decorations", "text-decoration:underlineline-through" in css("decoration"), True)
    check("rich-offset", "vertical-align:" in css("baseline"), True)
    check("rich-space", "".join(style("spaces").itertext()), "A   B")
    check("literal-text", "".join(style("literal").itertext()), "<a>Text</a> & <object/>")
    check("no-link", len(list(style("literal").iter(xhtml + "a"))), 0)
    check("no-object", len(list(style("literal").iter(xhtml + "object"))), 0)
    note = next(item.get_object() for item in reader.pages[1]["/Annots"]
                if item.get_object().get("/Subtype") == "/FreeText")
    check("note-rich", "".join(ET.fromstring(note["/RC"]).itertext()), "Note")
    check("note-storage", "/RV" not in note and "/RC" not in tree["rich"], True)
    check("note-default", "/DS" in note and note["/DS"] != tree["styled"]["/DS"], True)


def offline(folder, edition, check, jar):
    """Local PDFBox export against a second in-memory copy of the saved PDF."""
    folder = Path(folder).resolve()
    result = subprocess.run(
        ["java", "-Dpdfbox.fontcache=" + str(folder), "-cp", Path(jar).resolve(),
         Path(__file__).with_name("FieldTransfer.java").resolve()],
        cwd=folder, capture_output=True, timeout=120, check=True,
    )
    (folder / "fields-transfer.log").write_bytes(result.stdout + result.stderr)
    reports = dict(line.split("\t", 1) for line in result.stdout.decode("ascii").splitlines())
    for key, expected in {
        "required-flag": "true", "included-before": "3", "no-export-bit": "4",
        "empty-required": "Required: restrictions", "payload": "[left, restrictions]",
        "value-before": "Updated", "value-after": "Local", "required-after": "Ready",
        "excluded-after": "Right", "unrelated-after": "Outside",
    }.items():
        check(key, reports[key], expected)
