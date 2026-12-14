// ISO 32000-1 12.7.1-3 and ISO 32000-2 12.7.1-4.
// Use a fresh two-page document. Do not send form data or invoke any UI.
function fields(doc, check, edition) {
    function add(name, page, y) {
        return doc.addField(name, "text", page, [24, y, 272, y - 25]);
    }
    attempt("tree", function () {
        add("order.ship.name", 0, 760);
        add("order.ship.name", 1, 760);
        var name = doc.getField("order.ship.name");
        var city = add("order.ship.city", 0, 725);
        var other = add("invoice.name", 1, 725);
        name.defaultValue = "Ada";
        name.value = "Lin";
        city.defaultValue = "Paris";
        city.value = "Bonn";
        other.defaultValue = "Out";
        other.value = "Outside";
        check("root-count", doc.numFields, 3);
        check("group-count", doc.getField("order.ship").getArray().length, 2);
        check("group-name", doc.getField("order.ship").name, "order.ship");
        check("full-name", name.name, "order.ship.name");
        check("page-zero", doc.getField("order.ship.name.0").page, 0);
        check("page-one", doc.getField("order.ship.name.1").page, 1);
        check("shared-current", doc.getField("order.ship.name.1").value, "Lin");
        check("shared-default", doc.getField("order.ship.name.1").defaultValue, "Ada");
        doc.getField("order.ship.name.1").value = "Mia";
        check("shared-update", doc.getField("order.ship.name.0").value, "Mia");
        check("distinct-tree", other.value, "Outside");
        doc.resetForm(["order.ship"]);
        check("reset-current", name.value, "Ada");
        check("reset-sibling", city.value, "Paris");
        check("reset-excluded", other.value, "Outside");
        check("shared-type", doc.getField("order.ship.name.1").type, "text");
    });
    attempt("deep", function () {
        var path = "deep";
        for (var n = 1; n <= 40; n++) path += ".n" + n;
        var leaf = add(path, 1, 690);
        leaf.value = "Forty";
        check("deep-lookup", doc.getField(path).value, "Forty");
        check("deep-group", doc.getField("deep").getArray()[0].name, path);
    });
    attempt("labels", function () {
        var f = add("contact", 0, 690);
        f.userName = "Contact label";
        f.submitName = "export_contact";
        check("ui-label", doc.getField("contact").userName, "Contact label");
        check("export-label", doc.getField("contact").submitName, "export_contact");
        check("labels-distinct", f.name, "contact");
    });
    attempt("flags", function () {
        var f = add("restrictions", 0, 655);
        check("initial-flags", [f.readonly, f.required].join(","), "false,false");
        f.required = true;
        check("required", f.required, true);
        check("editable", f.readonly, false);
        f.value = "Set";
        f.readonly = true;
        check("readonly", f.readonly, true);
        check("flags-coexist", f.required, true);
    });
    attempt("types", function () {
        var sig = doc.addField("unsigned", "signature", 1, [24, 655, 272, 630]);
        var box = doc.addField("consent", "checkbox", 1, [24, 620, 44, 600]);
        var list = doc.addField("places", "listbox", 1, [24, 585, 272, 530]);
        list.setItems([["Paris", "FR"], ["Bonn", "DE"]]);
        list.currentValueIndices = 1;
        box.checkThisBox(0, true);
        check("types-four", [doc.getField("invoice.name").type,box.type,list.type,sig.type].join(","), "text,checkbox,listbox,signature");
        check("button-on", Boolean(box.isBoxChecked(0)), true);
        check("choice-export", list.value, "DE");
        check("unsigned-type", sig.type, "signature");
    });
    attempt("calculate", function () {
        var qty = add("qty", 0, 620);
        var sub = add("subtotal", 0, 585);
        var total = add("grand", 0, 550);
        qty.value = 2;
        sub.setAction("Calculate", "event.value = Number(this.getField('qty').value)*3;");
        total.setAction("Calculate", "event.value = Number(this.getField('subtotal').value)+1;");
        doc.calculateNow();
        check("order-index", sub.calcOrderIndex < total.calcOrderIndex, true);
        check("initial-calc", [sub.value,total.value].join(","), "6,7");
        qty.value = 5;
        check("edit-calc", [sub.value,total.value].join(","), "15,16");
    });
    attempt("triggers", function () {
        var f = add("trigger", 0, 515);
        var witness = add("witness", 0, 480);
        f.setAction("Validate", "this.getField('witness').value = 'validated';");
        f.setAction("MouseDown", "this.getField('witness').value = 'clicked';");
        f.value = "different";
        check("validate-trigger", witness.value, "validated");
    });
    attempt("quadding", function () {
        var left = add("left", 0, 445);
        var middle = add("middle", 0, 410);
        var right = add("right", 0, 375);
        middle.alignment = "center";
        right.alignment = "right";
        left.textFont = font.Helv;
        left.textSize = 12;
        middle.textSize = 0;
        right.textSize = 12;
        left.value = "Initial";
        middle.value = "Auto";
        right.value = "Right";
        check("alignments", [left.alignment,middle.alignment,right.alignment].join(","), "left,center,right");
        check("auto-size", middle.textSize, 0);
        check("fixed-size", left.textSize, 12);
        check("font-face", left.textFont, font.Helv);
        left.value = "Updated";
        check("plain-edit", left.value, "Updated");
    });
    attempt("rich", function () {
        var r = add("rich", 0, 340);
        r.richText = true;
        r.richValue = [{text:"Old"}];
        check("rich-initial", r.value, "Old");
        r.richValue = [{text:"Bold", fontWeight:700}, {text:"Italic", fontStyle:"italic"}];
        var spans = r.richValue;
        check("rich-bit", r.richText, true);
        check("rich-plain", r.value, "BoldItalic");
        check("rich-first", spans[0].text, "Bold");
        check("rich-second", spans[1].text, "Italic");
        check("bold", spans[0].fontWeight, 700);
        check("italic", spans[1].fontStyle, "italic");
    });
    attempt("style", function () {
        var f = add("styled", 0, 305);
        f.richText = true;
        var base = f.defaultStyle;
        base.textSize = 11;
        base.fontFamily = ["Helvetica", "sans-serif"];
        f.defaultStyle = base;
        f.richValue = [{text:"Blue", textColor:color.blue, textSize:14, alignment:"right"}];
        var span = f.richValue[0];
        check("default-size", f.defaultStyle.textSize, 11);
        check("override-size", span.textSize, 14);
        check("blue", color.equal(span.textColor,color.blue), true);
        check("span-align", span.alignment, "right");
    });
    attempt("decorations", function () {
        var r = add("decoration", 0, 270);
        r.richText = true;
        r.richValue = [{text:"Both", underline:true, strikethrough:true}];
        var span = r.richValue[0];
        check("underlined", span.underline === true || span.underline === "underline", true);
        check("struck", span.strikethrough, true);
    });
    attempt("baseline", function () {
        var r = add("baseline", 0, 235);
        r.richText = true;
        r.richValue = [{text:"x"}, {text:"2", superscript:true}];
        check("superscript", r.richValue[1].superscript, true);
        check("base-text", r.value, "x2");
    });
    attempt("stretch", function () {
        var r = add("stretch", 0, 200);
        r.richText = true;
        r.richValue = [{text:"Width", fontStretch:"condensed"}];
        check("condensed", r.richValue[0].fontStretch, "condensed");
    });
    attempt("spaces", function () {
        var r = add("spaces", 0, 165);
        r.richText = true;
        r.richValue = [{text:"A   B"}];
        check("space-plain", r.value, "A   B");
        check("space-rich", r.richValue[0].text, "A   B");
    });
    attempt("paragraphs", function () {
        var r = doc.addField("paragraphs", "text", 1, [24,500,272,435]);
        r.multiline = true;
        r.richText = true;
        r.richValue = [{text:"First\rSecond"}];
        check("two-lines", String(r.value).replace(/\r\n?/g, "\n"), "First\nSecond");
    });
    attempt("annotation", function () {
        var a = doc.addAnnot({type:"FreeText", page:1, rect:[24,405,272,370], contents:"Note"});
        a.richContents = [{text:"Note", fontWeight:700}];
        check("markup-text", a.richContents[0].text, "Note");
        check("markup-bold", a.richContents[0].fontWeight, 700);
    });
    attempt("literal-markup", function () {
        var r = add("literal", 1, 330);
        r.richText = true;
        var literal = "<a>Text</a> & <object/>";
        r.richValue = [{text:literal}];
        check("literal-text", r.value, literal);
        check("literal-span", r.richValue[0].text, literal);
    });
    attempt("fit", function () {
        var wide = add("wide", 1, 295);
        var thin = doc.addField("thin", "text", 1, [24,260,90,235]);
        thin.textSize = 0;
        wide.textSize = 0;
        thin.value = "ABCDEFGHIJKLMNO";
        wide.value = "ABCDEFGHIJKLMNO";
        check("width-input", thin.value, wide.value);
        check("width-auto", [thin.textSize,wide.textSize].join(","), "0,0");
    });
}
