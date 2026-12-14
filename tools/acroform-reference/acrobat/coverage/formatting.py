"""Independent, pre-populated text examples for reader and round-trip observations."""
from xml.etree import ElementTree as ET

from pypdf.generic import (
    ArrayObject, ContentStream, DecodedStreamObject, DictionaryObject,
    NameObject as Name, NumberObject as Number, TextStringObject as Text,
)


def obj(**values):
    return DictionaryObject({Name("/" + k): v for k, v in values.items()})


def numbers(*items):
    return ArrayObject(map(Number, items))


def prepare(writer, edition):
    page = writer.pages[0]
    widgets = ArrayObject()
    page[Name("/Annots")] = widgets

    def font(base):
        return writer._add_object(obj(Type=Name("/Font"), Subtype=Name("/Type1"), BaseFont=Name(base)))

    form = obj(Fields=ArrayObject(), DR=obj(Font=obj(Test=font("/Helvetica"))),
               DA=Text("/Test 11 Tf 0 g"))
    writer.root_object[Name("/AcroForm")] = writer._add_object(form)

    def widget(title, top, **entries):
        data = obj(T=Text(title), Type=Name("/Annot"), Subtype=Name("/Widget"),
                   P=page.indirect_reference, Rect=numbers(28, top - 48, 350, top), **entries)
        ref = writer._add_object(data)
        widgets.append(ref)
        form["/Fields"].append(ref)

    # AcroForm /DR and the existing appearance deliberately bind /Test
    # to different font objects. Non-identity scale and unusual translations
    # make a wholesale replacement of Tm observable.
    stream = DecodedStreamObject()
    stream.update(obj(Type=Name("/XObject"), Subtype=Name("/Form"), BBox=numbers(0, 0, 322, 48),
                      Resources=obj(Font=obj(Test=font("/Courier")))))
    stream.set_data(b"/Tx BMC q BT /Test 11 Tf 1.25 0 0 1 43 27 Tm (Before) Tj ET Q EMC")
    widget("matrix", 760, FT=Name("/Tx"), V=Text("Before"),
           DA=Text("/Test 11 Tf 1.25 0 0 1 43 27 Tm 0 g"), AP=obj(N=writer._add_object(stream)))
    spec = "3.3" if edition == "2.0" else "2.4"
    producer = '' if edition == '2.0' else ' xfa:APIVersion="test:1.0.0"'
    prefix = ('<body xmlns="http://www.w3.org/1999/xhtml" '
              'xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/" '
              f'xfa:contentType="text/html" xfa:spec="{spec}"{producer}>')
    examples = [
        ("indent", "margin-left:6pt;text-indent:3pt;margin-top:2pt"),
        ("tracking", "letter-spacing:1.5pt"),
        ("scales", "xfa-font-horizontal-scale:120%;xfa-font-vertical-scale:85%"),
        ("kern", "kerning-mode:pair"),
        ("ordered", ""),
    ]
    for i, (name, css) in enumerate(examples):
        if name == "ordered":
            content = '<ol start="4"><li>AV</li><li>WA</li></ol>'
            plain = "AV\rWA"
        elif name == "indent":
            content, plain = f'<p style="{css}">AV</p>', "AV"
        else:
            content, plain = f'<p><span style="{css}">AV</span></p>', "AV"
        widget(name, 690 - i * 70, FT=Name("/Tx"), Ff=Number(33558528),
               V=Text(plain), RV=Text(prefix + content + "</body>"), DS=Text("font-size:11pt"))


def verify(reader, edition, check):
    form = reader.root_object["/AcroForm"]
    fields = {ref.get_object()["/T"]: ref.get_object() for ref in form["/Fields"]}
    check("button-events", sorted(fields["focus"]["/AA"].keys()), ["/Fo"])
    field = fields["matrix"]
    check("changed", field.get("/V"), "After")
    ap = field["/AP"]["/N"]
    ops = ContentStream(ap, reader).operations
    matrices = [list(map(float, args)) for args, op in ops if op == b"Tm"]
    check("matrix-scale", [m[:4] for m in matrices], [[1.25, 0.0, 0.0, 1.0]])
    check("translation", bool(matrices) and matrices[0][4:] != [43.0, 27.0], True)
    fonts = ap["/Resources"]["/Font"]
    check("local-resource", str(fonts["/Test"]["/BaseFont"]) if "/Test" in fonts else None, "/Courier")
    check("default-resource", str(form["/DR"]["/Font"]["/Test"]["/BaseFont"]), "/Helvetica")
    for key, token in [("indent", "text-indent:3pt"), ("tracking", "letter-spacing:1.5pt"),
                       ("scales", "xfa-font-horizontal-scale:120%"), ("kern", "kerning-mode:pair")]:
        root = ET.fromstring(str(fields[key]["/RV"]))
        check(key, any(token in node.get("style", "") for node in root.iter()), True)
    root = ET.fromstring(str(fields["ordered"]["/RV"]))
    ordered = root.find("{*}ol")
    check("ordered", (ordered.get("start"), [li.text for li in ordered]) if ordered is not None else None,
          ("4", ["AV", "WA"]))
