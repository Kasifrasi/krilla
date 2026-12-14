"""Independent checks on the control dictionaries saved by Acrobat."""
from pypdf.generic import ArrayObject, DictionaryObject, NameObject, NumberObject, TextStringObject


def prepare(writer, edition):
    # FileSelect cannot be set by an unprivileged Acrobat script. Supply a
    # completely empty and unbound field, with no path or action.
    def dictionary(**entries):
        return DictionaryObject({NameObject("/" + k): v for k, v in entries.items()})

    def widget(name, y, **entries):
        rect = ArrayObject(map(NumberObject, (400, y, 535, y + 22)))
        field = dictionary(T=TextStringObject(name), Rect=rect, Subtype=NameObject("/Widget"),
                           P=page.indirect_reference, **entries)
        ref = writer._add_object(field)
        page["/Annots"].append(ref)
        return ref

    page = writer.pages[1]
    page[NameObject("/Annots")] = ArrayObject()
    upload = widget("upload", 110, FT=NameObject("/Tx"), Ff=NumberObject(1 << 20))
    owner = dictionary(T=TextStringObject("owner"), FT=NameObject("/Btn"),
                       Opt=ArrayObject([TextStringObject("Mail")]))
    parent = writer._add_object(owner)
    child = widget("inherited", 70, Parent=parent, AS=NameObject("/Off"))
    owner[NameObject("/Kids")] = ArrayObject([child])
    # A widgetless radio has no activation target. Observe preservation only.
    unplaced = writer._add_object(dictionary(T=TextStringObject("unplaced"), FT=NameObject("/Btn"),
                                              Ff=NumberObject(49152), V=NameObject("/Off")))
    form = dictionary(Fields=ArrayObject([upload, parent, unplaced]))
    writer.root_object[NameObject("/AcroForm")] = writer._add_object(form)


def verify(reader, edition, check):
    fields = {f.get_object()["/T"]: f.get_object() for f in reader.root_object["/AcroForm"]["/Fields"]}
    for name, ft in (("press", "Btn"), ("active", "Btn"), ("single", "Btn"), ("plain", "Tx"),
                     ("choice", "Ch"), ("list", "Ch"), ("sign", "Sig")):
        check(name + "-type", fields[name]["/FT"], "/" + ft)

    def flags(field, *bits):
        return [bool(int(fields[field].get("/Ff", 0)) & (1 << (bit - 1))) for bit in bits]

    unplaced = fields["unplaced"]
    check("unplaced", [flags("unplaced", 15, 16), unplaced.get("/V"), "/Kids" in unplaced,
                       "/Subtype" in unplaced], [[True, True], "/Off", False, False])
    check("push", flags("press", 16, 17), [False, True])
    check("momentary", [k for k in ("/V", "/DV") if k in fields["press"]], [])
    check("check", flags("active", 16, 17), [False, False])
    check("check-state", fields["active"].get("/AS"), fields["active"]["/V"])
    check("check-on", fields["active"]["/V"] not in ("/Off", ""), True)
    check("copy-off", [kid.get_object()["/AS"] for kid in fields["copy"]["/Kids"]], ["/Off", "/Off"])
    check("radio", flags("single", 15, 16, 17, 26), [True, True, False, False])
    check("unison", flags("together", 26), [True])
    one = fields["single"]
    kids = [ref.get_object() for ref in one["/Kids"]]
    check("radio-states", [kid["/AS"] for kid in kids], ["/Off", one["/V"], "/Off"])
    check("active-index", one["/V"], "/1")
    check("radio-opt", list(one["/Opt"]), ["same", "same", "Grüße"])
    check("radio-ap", [set(kid["/AP"]["/N"]) <= {"/Off", "/" + str(i)} for i, kid in enumerate(kids)], [True] * 3)
    check("number-names", ["/" + str(i) in kid["/AP"]["/N"] for i, kid in enumerate(kids)], [True] * 3)
    check("unison-states", [k.get_object()["/AS"] for k in fields["together"]["/Kids"]],
          ["/same", "/same", "/Off"])
    check("parent-opt", list(fields["owner"]["/Opt"]), ["Mail"])
    check("txflags", flags("plain", 13, 23, 24), [False, True, True])
    check("multi", flags("multiple", 13, 24), [True, False])
    check("password", flags("secret", 14), [True])
    check("no-secret", fields["secret"].get("/V", ""), "")
    check("fileselect", flags("upload", 21), [True])
    check("comb", flags("cells", 13, 14, 21, 25), [False, False, False, True])
    check("max", fields["cells"]["/MaxLen"], 4)
    check("rich", flags("rich", 26), [True])
    check("pair", ["/RV" in fields["rich"], fields["rich"].get("/V")], [True, "Note"])
    check("plain", fields["plain"]["/V"], "ABC")
    check("plain-da", "Tf" in fields["plain"]["/DA"], True)
    check("list", flags("list", 18, 22), [False, True])
    check("combo", flags("choice", 18, 19, 22, 27), [True, False, False, True])
    check("editable", flags("free", 18, 19, 23, 27), [True, True, True, False])
    check("opt", [list(p) for p in fields["list"]["/Opt"]], [["z", "Zulu"], ["a", "Alpha"], ["b", "Beta"]])
    check("string", fields["choice"]["/Opt"][2], "Other")
    check("offset", fields["list"].get("/TI", 0), 0)
    check("index-array", list(fields["list"]["/I"]), [0, 2])
    check("multi-value", list(fields["list"]["/V"]), ["z", "b"])
    check("scalar", fields["choice"]["/V"], "de")
    check("dup-index", list(fields["choice"]["/I"]), [1])
    check("plain-ap", "/N" in fields["plain"]["/AP"], True)
    check("choice-ap", "/N" in fields["choice"]["/AP"], True)

    # A missing /Off drawing is permitted. Preserve the observed state names.
    check("off-case", all(k.lower() != "/off" or k == "/Off" for kid in kids
                          for k in kid["/AP"]["/N"]), True)
    if edition == "2.0":
        missing = []
        for page in reader.pages:
            for ref in page["/Annots"]:
                w = ref.get_object()
                if w["/Subtype"] == "/Widget" and "/AP" not in w:
                    x, y, x1, y1 = w["/Rect"]
                    if x != x1 or y != y1:
                        missing.append(w.get("/T", str(ref.idnum)))
        check("required-ap", missing, [])


def conflicts(writer):
    """Leave V unchanged and introduce specific AS and I contradictions."""
    fields = {ref.get_object()["/T"]: ref.get_object()
              for ref in writer.root_object["/AcroForm"]["/Fields"]}
    box = fields["active"]
    radio = fields["single"]
    kids = [ref.get_object() for ref in radio["/Kids"]]
    if box["/V"] == "/Off" or radio["/V"] != "/1" or list(fields["list"]["/V"]) != ["z", "b"]:
        raise ValueError("Unexpected baseline for conflict probes")
    # /Off is optional. Give the check box a named on appearance.
    stream = kids[1]["/AP"]["/N"].raw_get("/1")
    box[NameObject("/AP")] = DictionaryObject({
        NameObject("/N"): DictionaryObject({box["/V"]: stream})
    })
    box[NameObject("/AS")] = NameObject("/Off")
    radio[NameObject("/V")] = NameObject("/0")
    fields["list"][NameObject("/I")] = ArrayObject([NumberObject(1)])
